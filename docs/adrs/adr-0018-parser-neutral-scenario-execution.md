# Architectural decision record (ADR) 0018: expose parser-neutral scenario execution

## Status

Accepted.

Amended (2026-12-31): Stages 1 to 3 have landed, including the roadmap 13.2.1
cutover of the Gherkin macros (issue #1144); see [Amendments](#amendments).

## Date

2026-07-13

## Context and problem statement

rstest-bdd currently combines a reusable runtime with a Gherkin-specific
compile-time frontend. The runtime crate owns the step registry, placeholder
matching, fixture validation, synchronous and asynchronous step handlers,
returned-value propagation primitives, skip signals, and structured
step-execution errors. The procedural macro crate parses `.feature` files and
generates the remaining scenario orchestration code.

The generated scenario loop currently owns policy that is not intrinsically
Gherkin-specific. It executes steps in order, inserts step return values into
`StepContext`, stops after a failure or skip, records skipped work, and
converts terminal failures into panics for the Rust test harness. This policy
exists as quoted generated code rather than as a public runtime function.

Trymark proposes a standalone Markdown frontend for literate behavioural tests.
The stock Trymark executable must run in repositories that contain no
`Cargo.toml` and no user-authored Rust. It can still depend internally on
rstest-bdd and link a ready-made set of process, workspace, observation, and
oracle steps. Reusing only `execute_step` would force Trymark to reproduce the
scenario loop and its lifecycle policy. The two products would then own subtly
different definitions of skip handling, return propagation, cleanup, and
failure reporting.

Other non-Gherkin frontends could encounter the same boundary. A runtime API
that accepts an already-parsed scenario would let frontends supply steps
without translating them into temporary Gherkin or generated Rust source.

The decision is whether rstest-bdd should expose parser-neutral scenario
orchestration as a supported runtime API, and how to do so without weakening
the existing Gherkin and rstest integrations.

## Decision drivers

- Keep one canonical implementation of scenario order, skip, failure, returned
  value, and lifecycle policy.
- Let a standalone executable use rstest-bdd without invoking the Rust test
  harness or generating Rust code.
- Preserve the existing Gherkin macros and their `cargo test` behaviour.
- Keep Markdown syntax, process execution, snapshots, and Trymark reporting out
  of rstest-bdd.
- Return structured outcomes to callers instead of forcing every caller through
  a panic boundary.
- Retain link-time step registration and typed fixture extraction for linked
  Rust step packs.
- Coordinate the runner with ADR 0012's guard-based `StepContext` borrowing and
  before- and after-scenario lifecycle direction.
- Keep source locations accurate for frontends whose scenarios do not originate
  in `.feature` files.
- Avoid a premature crate split or general workflow abstraction.

## Requirements

### Functional requirements

1. A caller can construct a scenario from a name, tags, source identity, and an
   ordered collection of step invocations.
2. Each step invocation carries a keyword, text, optional doc string, optional
   data table, and optional source location.
3. The runtime executes the same registered steps that Gherkin-generated tests
   execute today.
4. The synchronous and asynchronous runners apply equivalent policy.
5. A returned step value becomes available to later steps through the existing
   unambiguous type-matching rule.
6. A skip stops later steps and returns a structured skipped outcome with the
   step index and optional reason.
7. A failure stops later steps and returns a structured failed outcome with the
   step index and execution error.
8. Before-scenario and after-scenario lifecycle hooks run according to ADR 0012,
   including after failure and skip.
9. Existing generated tests can translate the structured outcome into their
   current Rust test-harness and reporting behaviour.
10. External runners can render their own reports and choose their own aggregate
    process exit-code policy.

### Technical requirements

1. The parser-neutral plan contains no `gherkin` Abstract Syntax Tree (AST),
   Markdown, Trymark, Clap, process, snapshot, or reporter types.
2. The runtime runner does not panic for an ordinary scenario failure. It
   returns a typed outcome. Panics from step handlers remain represented
   through the existing step-error machinery.
3. The initial change is additive. Existing step macros, scenario macros,
   `execute_step`, and `execute_step_async` continue to work.
4. The procedural macro crate delegates canonical scenario-loop policy to the
   runtime after migration. It does not maintain a second implementation.
5. Link-time `inventory` registration remains the Rust extension mechanism.
   This ADR does not introduce runtime loading of Rust libraries.
6. The API permits frontends to retain richer source maps without forcing those
   maps into rstest-bdd's core types.
7. The public plan supports both statically generated Gherkin scenarios and
   dynamically parsed frontends without requiring avoidable copies at every
   step.
8. The runner and lifecycle API settle together. No Trymark-specific cleanup
   protocol may become a competing source of truth.

## Options considered

### Option A: implement an independent Trymark engine

Trymark could copy the step-matching concepts it needs or define its own
actuator, sensor, and oracle registry.

Rejected. This would duplicate the behaviour already owned by rstest-bdd and
would create two incompatible extension ecosystems. Skip, async, fixture, and
lifecycle semantics would drift even if the initial implementations looked
similar.

### Option B: lower Markdown into temporary Gherkin

Trymark could translate headings and fences into a generated `.feature` file,
then invoke the existing macro or parser path.

Rejected. A generated intermediate document would degrade source locations,
force fence metadata through Gherkin doc-string and table encodings, and expose
users to errors in text they never wrote. It would also retain a compile-time
Rust boundary that the standalone executable does not need.

### Option C: generate and compile a temporary Rust test crate

Trymark could generate scenario functions and use the existing procedural
macros unchanged.

Rejected for the stock runner. This would require Cargo in non-Rust
repositories, add compilation latency, and turn a language-neutral CLI test
into a Rust build. A custom linked Trymark runner remains a valid extension
path, but it must not define the default experience.

### Option D: expose a parser-neutral runtime plan and scenario runner

rstest-bdd exposes structured plan and outcome types plus synchronous and
asynchronous runner functions. Existing macros and Trymark both delegate to the
same implementation.

Accepted as the proposed direction. It reuses the current runtime architecture
and removes policy from generated code without making rstest-bdd aware of
Markdown.

### Option E: extract a new shared core crate immediately

The project could first move the registry, context, execution, plan, and runner
into a new `rstest-bdd-core` crate, with Gherkin and rstest integrations
layered above it.

Deferred. The conceptual split may become useful, particularly if the existing
runtime's `gherkin` dependency proves undesirable for standalone consumers.
Doing it before the public runner exists combines two architectural changes and
makes review harder. The first implementation should add the boundary inside
`rstest-bdd`; later evidence can justify extraction.

| Topic                           | Independent engine | Temporary Gherkin or Rust | Parser-neutral runner | Immediate core crate   |
| ------------------------------- | ------------------ | ------------------------- | --------------------- | ---------------------- |
| One execution policy            | No                 | Partly                    | Yes                   | Yes                    |
| Source fidelity                 | Yes                | No                        | Yes                   | Yes                    |
| No Rust setup for stock Trymark | Yes                | No                        | Yes                   | Yes                    |
| Change to rstest-bdd            | None               | Small frontend workaround | Focused runtime API   | Large package refactor |
| Risk of semantic drift          | High               | Medium                    | Low                   | Low                    |
| Initial implementation cost     | Medium             | Medium                    | Medium                | High                   |

_Table 1: Trade-offs between the considered execution architectures._

## Decision outcome and proposed direction

rstest-bdd will expose parser-neutral scenario execution from its runtime
crate. The Gherkin macros will become one frontend over that API. Trymark can
become a second frontend while shipping as an independent repository and
executable.

### Scenario plan

The runtime will define a source-neutral execution view. The exact ownership
shape remains an implementation detail to settle through a focused API spike,
but it must support borrowed static data from generated tests and owned dynamic
data from external parsers.

The first plan contract includes tags and `allow_skipped`; they are not
deferred to a later policy object. The representation must support both
generated borrowed static sources and external owned sources. Its final
ownership shape, field names, and type names remain free to evolve until the
Stage 1 compatibility review.

The following snippet is illustrative only. It does not establish final public
field or type names, lifetime syntax, or ownership representation:

```rust,no_run
pub struct ScenarioPlan<'a> {
    pub name: &'a str,
    pub tags: &'a [String],
    pub source: ScenarioSource<'a>,
    pub steps: &'a [StepInvocation<'a>],
    pub allow_skipped: bool,
}

pub struct StepInvocation<'a> {
    pub keyword: StepKeyword,
    pub text: &'a str,
    pub docstring: Option<&'a str>,
    pub table: Option<&'a [&'a [&'a str]]>,
    pub source: Option<SourceLocation<'a>>,
}

pub struct ScenarioSource<'a> {
    pub path: &'a str,
    pub line: Option<u32>,
}

pub struct SourceLocation<'a> {
    pub path: &'a str,
    pub line: u32,
    pub column: Option<u32>,
}
```

The semantic contract is binding even while that representation remains open. A
frontend may own a richer plan and borrow it into this execution view.
rstest-bdd will not own Markdown byte ranges, inline-edit targets, or snapshot
metadata.

### Structured outcome

The runner will return a complete terminal outcome rather than panic:

The following snippet is illustrative only. It does not establish final public
field or type names, or the final representation of the outcome:

```rust,no_run
pub enum ScenarioOutcome {
    Passed {
        steps: Vec<StepOutcome>,
    },
    Skipped {
        at: usize,
        source: Option<SourceLocation>,
        message: Option<String>,
        forced_failure: bool,
        steps: Vec<StepOutcome>,
    },
    Failed {
        at: usize,
        source: Option<SourceLocation>,
        error: ExecutionError,
        steps: Vec<StepOutcome>,
    },
}
```

`StepOutcome` will retain enough information for a caller to report completed,
skipped, bypassed, and failed steps without re-running registry lookup. Every
such outcome exposes `source() -> Option<&SourceLocation>`. Terminal `Skipped`
and `Failed` outcomes carry `source: Option<SourceLocation>` alongside the
terminal step index. The final names and representation remain subject to the
Stage 1 compatibility review, but these accessors and source semantics are
binding.

Each terminal outcome contains exactly one `StepOutcome` for every invocation
in the plan, in plan order. After a terminal skip or failure, every remaining
invocation is recorded as `Bypassed`; diagnostics or reporter configuration
must not change this sequence.

`SourceLocation` consists of a path, a one-based line, and an optional
one-based column measured in Unicode scalar values. Locations are never added to
`ExecutionError` and are never inferred by parsing error strings.

The runner surface will provide synchronous and asynchronous forms:

The first runner accepts a per-run `ScenarioScope` lifecycle token, not a bare
`&mut StepContext`. The scope is consumed once and cannot be reused. It owns
the lifecycle and cleanup guard around the otherwise caller-backed context.

```rust,no_run
pub fn run_scenario(
    plan: &ScenarioPlan<'_>,
    scope: ScenarioScope<'_>,
) -> ScenarioOutcome;

pub async fn run_scenario_async(
    plan: &ScenarioPlan<'_>,
    scope: ScenarioScope<'_>,
) -> ScenarioOutcome;
```

### Canonical execution sequence

The runner owns the following sequence:

1. Enter the scenario lifecycle and run before-scenario hooks.
2. Resolve each invocation through the existing step registry.
3. Validate its fixture requirements.
4. Execute the selected synchronous or asynchronous handler.
5. Insert any returned value into `StepContext` under the existing unique-type
   rule.
6. Record the completed step outcome.
7. Stop after a skip or failure and append a `Bypassed` outcome for every
   remaining invocation, regardless of reporting or diagnostics configuration.
8. Run after-scenario cleanup on every terminal path.
9. Return `Passed`, `Skipped`, or `Failed` without panicking.

This sequence becomes normative. Macro code generation may construct static
arrays and adapters, but it must not carry an independent result-handling loop.

### Skip parity

A successfully skipped step remains `Skipped` in every configuration. Its
`forced_failure` value is exactly `!allow_skipped && fail_on_skipped`. The
runner resolves `fail_on_skipped` once per run, using programmatic
configuration first, then `RSTEST_BDD_FAIL_ON_SKIPPED`, and finally `false`.
Both runner forms use that resolved value. Macro-generated tests and external
frontends must use the same resolution rather than implementing separate
skip-failure policy.

**Skip-parity matrix.** This matrix defines the step outcome and forced-failure
value for each combination of `allow_skipped` and `fail_on_skipped`.

| `allow_skipped` | `fail_on_skipped` | Step outcome | `forced_failure` |
| --------------- | ----------------- | ------------ | ---------------- |
| `false`         | `false`           | `Skipped`    | `false`          |
| `false`         | `true`            | `Skipped`    | `true`           |
| `true`          | `false`           | `Skipped`    | `false`          |
| `true`          | `true`            | `Skipped`    | `false`          |

The verification suite must execute and assert all four rows. They are part of
the parity contract, including when an aggregate caller later treats a forced
skip as a failure.

### Lifecycle and outcome contract

Once a scenario scope begins, cleanup and the after-scenario hook run exactly
once on every listed terminal path:

**Lifecycle terminal-path matrix.** This matrix describes step execution,
after/cleanup handling, including after/cleanup failures, and the primary
outcome for each terminal path.

| Path                          | Step execution                 | After/cleanup | Primary outcome                       |
| ----------------------------- | ------------------------------ | ------------- | ------------------------------------- |
| Before-hook failure           | No steps run                   | Exactly once  | Before failure wins                   |
| Step pass                     | Eligible steps continue        | Exactly once  | Step results decide                   |
| Step skip                     | Later steps are bypassed       | Exactly once  | Normal skip remains terminal          |
| Step failure                  | Later steps are bypassed       | Exactly once  | Step failure wins                     |
| Resolution or fixture failure | Later steps are bypassed       | Exactly once  | Resolution/fixture failure wins       |
| Panic or unwind               | Execution stops as applicable  | Exactly once  | Panic/step failure wins               |
| After/cleanup failure         | Steps complete or are bypassed | Exactly once  | Failed when no earlier failure exists |

An after/cleanup failure is retained as a secondary cleanup diagnostic when a
primary before or step failure exists. When there is no primary failure,
including a normal skipped terminal, an after failure returns `Failed` and is
attributed to the after lifecycle. The public outcome must expose this primary
versus cleanup distinction without requiring these illustrative type names.

### Asynchronous cancellation

Dropping a pending `run_scenario_async` future cancels the run. The in-flight
step or lifecycle-hook future is dropped, no `ScenarioOutcome` or cancellation
report is returned, and an awaited after hook is not guaranteed to run after
cancellation. Only synchronous cleanup performed by dropping the
`ScenarioScope` is guaranteed in that case. Step and hook resources must
therefore be cancellation-safe in `Drop`. Normal completion still runs the
after hook exactly once.

### Gherkin macro integration

The existing `#[scenario]` and `scenarios!` macros will continue to parse and
validate Gherkin at compile time. Their generated tests will:

1. construct or reference a parser-neutral plan;
2. build `StepContext` from rstest fixtures and harness context;
3. call the synchronous or asynchronous scenario runner;
4. preserve existing skip and bypassed-step reporting; and
5. translate a failed outcome into the Rust test harness's failure mechanism.

The generated test remains the boundary that may panic for a failed scenario.
The runtime runner itself does not.

### Source-neutral diagnostics

New plan and outcome types will use source-neutral terms such as `source` and
`source_path`. Existing public fields named `feature_path` remain available
during the additive migration. New reporting code should use source-neutral
accessors or wrapper types. A later pre-1.0 breaking release may rename legacy
fields if the migration cost is justified.

The new runner will pair an `ExecutionError` with the invocation's source
location through the structured outcome. A Markdown frontend can therefore
point at the heading or fence that produced a step without extending
`ExecutionError` with Markdown concepts.

### Extension boundary

The stock Trymark executable links standard step packs into the normal
rstest-bdd inventory. Custom Rust step packs require a custom linked runner,
because `inventory` is a link-time mechanism. Language-neutral extensions use
Trymark's external-driver protocol and do not alter rstest-bdd.

This ADR does not add runtime mutation of the global registry. If a future
consumer requires runtime step registration, that need requires a separate ADR
because it changes duplicate detection, determinism, and concurrency policy.

## Goals and non-goals

### Goals

- Make rstest-bdd's scenario policy reusable outside generated Rust tests.
- Keep Gherkin and Markdown frontends semantically aligned.
- Let Trymark ship a prebuilt standalone binary with standard linked steps.
- Improve rstest-bdd by moving policy out of procedural macro output.
- Give callers structured data for reports, exit codes, and source-aware
  diagnostics.

### Non-goals

- Add Markdown parsing or Trymark step packs to rstest-bdd.
- Standardize a universal Behaviour-Driven Development (BDD) interchange
  format.
- Replace rstest fixtures, harness adapters, or the existing Gherkin frontend.
- Add dynamic Rust plugin loading.
- Specify Trymark's document dialect, snapshot format, driver protocol, or CLI.
- Extract a new core crate in the first implementation.
- Stabilize exact ownership, allocation, or source-span representations in this
  ADR.

## Compatibility and migration

The change starts as an additive API. Existing users need not modify feature
files, step definitions, fixture declarations, or test commands.

The migration proceeds in four stages.

### Stage 1: add plan, outcome, and runner APIs

Implement the parser-neutral types and the canonical runner alongside the
existing generated loop. Begin with a compatibility review of borrowed and
owned plans, public outcomes, and source accessors; stabilize the public types
and accessors before exposing them. The `Passed`, `Skipped`, and `Failed`
semantics, source accessors, and lifecycle rules above are binding during that
review. Add direct runtime tests for synchronous and asynchronous plans.

### Stage 2: prove semantic parity

Run the existing macro-generated scenario corpus through both paths in a test
configuration. Compare terminal status, executed-step order, returned-value
propagation, skip position, bypassed steps, fixture diagnostics, and handler
failures. The two paths must agree before macro migration.

### Stage 3: switch generated scenarios to the runtime runner

Change macro output to build a plan and call the runtime API. Remove the old
result-handling loop after parity tests pass. Retain only thin generated
adapters for fixture setup, harness integration, outline values, and
translation to the Rust test harness.

### Stage 4: validate an external frontend

Use Trymark, or a small conformance frontend if Trymark is not yet available,
to parse scenarios at runtime and execute standard linked steps. This stage
proves that the API is genuinely parser-neutral rather than merely a rearranged
Gherkin implementation.

A later release may deprecate Gherkin-specific runtime field names or extract a
core crate. Those changes need explicit migration notes and do not form part of
the initial acceptance criteria.

## Amendments

### 2026-12-31: stages 1 to 3 landed

Stage 1 (the plan, outcome, and runner APIs) and Stage 2 (the parity properties
and the macro differential fixtures) landed before issue #1144. Stage 3 landed
in issue #1144: `#[scenario]` and `scenarios!` generate a plan with
`macro_plan` and call `run_plan_sync`, `run_plan_async`, or `run_plan_harness`,
which go through `run_scenario` or `run_scenario_async`. The generated step
loop, skip handler, and report guard are gone; the macros keep fixture setup,
harness selection, outline values, return-shape handling, and the final panic.
Record publication still goes through the conversion of ADR 0044.

The verification strategy's statement that "the runner does not need formal
verification at introduction" was revisited for the outcome fold: the pure
decision kernel (`terminal_of`, `first_terminal_index`, `resolve_skip_policy`,
`fold_harness_result`) is now proved in `verus/scenario_fold/` with six seeded
negative controls and a trust audit, alongside the property and differential
tests. The lifecycle, cancellation, skip-parity, and source-location tests of
items 1 to 8 remain the runtime's evidence. The proof covers the status-level
kernel and abstract driver model; failure payload identity, production driver
loops and the proof/production enum boundary remain with the property,
differential, golden and mutation evidence.

## Verification strategy

The parser-neutral runner changes the semantic centre of the framework. Its
verification must cover policy, not merely API examples.

1. **Conformance tests.** Feed equivalent scenarios through existing Gherkin
   macro generation and the direct runtime API. Assert identical step order,
   fixture access, return propagation, skips, bypassed-step records, and errors.
2. **Synchronous and asynchronous equivalence.** For steps that support both
   modes, run the same plans through both functions and compare structured
   outcomes.
3. **Skip parity tests.** Exercise the four `allow_skipped` and
   `fail_on_skipped` combinations and assert `Skipped` plus the exact
   `forced_failure` rule. Vary the programmatic, environment, and default
   sources of `fail_on_skipped`, then compare synchronous, asynchronous,
   macro-generated, and external-frontend paths using the same resolved value.
4. **Lifecycle tests.** In coordination with ADR 0012, prove before-scenario and
   after-scenario hooks run exactly once on before failure, step pass, skip,
   failure, resolution or fixture failure, and panic or unwind. Assert primary
   failure precedence and secondary cleanup diagnostics.
5. **Cancellation tests.** Deterministically drop an async run during a step,
   before hook, and after hook. Assert in-flight futures are dropped, no
   outcome or cancellation report is returned, synchronous scope-drop cleanup
   is retained, awaited after hooks are not assumed after cancellation, and
   normal completion still runs after exactly once.
6. **Property-based sequence tests.** Generate bounded step sequences with pass,
   return, skip, and failure handlers. Assert that no step after a terminal
   event executes, values become visible only after their producing step, and
   cleanup always occurs.
7. **Source-location tests.** Execute plans whose source paths are not
   `.feature` files and prove outcomes preserve the supplied locations without
   Gherkin parsing.
8. **Compile and migration tests.** Keep the public macros' existing successful
   and compile-fail fixtures unchanged while their generated implementation
   moves to the runner.

The runner does not need formal verification at introduction. Property-based
sequence tests and dual-path conformance provide the stronger return for this
bounded state machine. A later model-checking spike remains available if
lifecycle interactions grow beyond those tests.

## Consequences

### Positive consequences

- rstest-bdd becomes a reusable behavioural runtime, not only a Gherkin macro
  implementation.
- Trymark can offer a standalone, language-neutral user experience without
  duplicating execution semantics.
- Procedural macro output shrinks and delegates more policy to ordinary,
  testable Rust functions.
- External frontends receive structured outcomes instead of parsing panic text.
- Source-aware reporters can use their native source maps while sharing the
  execution engine.

### Costs and trade-offs

- The public runtime surface grows and acquires compatibility obligations.
- The plan must balance static generated data against dynamically parsed owned
  data; a poor ownership design could create copies or awkward lifetimes.
- The macro migration temporarily maintains two execution paths for parity
  testing.
- ADR 0012's lifecycle work and this runner cannot be designed independently.
- A prebuilt Trymark binary still cannot discover arbitrary Rust step crates at
  runtime; custom Rust extensions require a linked runner.

## Known risks and limitations

- A parser-neutral type can become a lowest-common-denominator interchange
  format. Keep it limited to information the execution engine needs.
- Exposing detailed per-step outcomes may accidentally freeze internal registry
  or error representations. Prefer opaque accessors where future change is
  plausible.
- An observer or event-listener interface may appear convenient for reporters,
  but callbacks can create re-entrancy and lifetime complexity. Structured
  terminal outcomes are sufficient for the first API.
- The existing runtime crate still depends on `gherkin` for compatibility
  types. This does not prevent Trymark adoption, but it may motivate a later
  crate split or optional dependency.
- Parallel scenario execution remains a caller concern. The runner executes one
  scenario; it does not schedule suites.

## Implementation follow-ups

These follow-ups do not reopen the accepted contract. They cover delivery and
packaging details after the Stage 1 compatibility review:

- Choose the release timing for macro migration alongside ADR 0012's planned
  v0.7.0 breaking work.
- Evaluate whether the `gherkin` dependency should become optional after the
  runner lands.
- Reassess a later `rstest-bdd-core` extraction when implementation evidence
  justifies separating the runtime crate.

## Governs

- The parser-neutral scenario-plan and structured-outcome API in `rstest-bdd`.
- Migration of generated scenario-loop policy from `rstest-bdd-macros` into the
  runtime.
- Non-Gherkin linked frontends, including Trymark, that execute rstest-bdd step
  inventories.

This ADR does not govern Trymark's Markdown syntax, standard steps, process
model, snapshot format, external-driver protocol, or distribution.
