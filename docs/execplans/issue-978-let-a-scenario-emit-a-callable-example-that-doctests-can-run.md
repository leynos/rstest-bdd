# Let `#[scenario]` emit a callable example that doctests can run

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch: `issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run`

Roadmap item: none; this closes GitHub issue
[#978](https://github.com/leynos/rstest-bdd/issues/978).

## Purpose / big picture

A crate that publishes a `#[scenario]` example in Markdown cannot execute that
example from a doctest. The macro always emits a test attribute, `rstest` then
emits `#[test]`, and rustdoc removes `#[test]` items from the doctest crate.
The generated function cannot even be called by name.

After this change, `#[scenario(path = "...", attributes = [])]` emits a plain
synchronous function under the annotated name. A doctest can call that function
directly; the function still runs the selected Gherkin scenario through the
existing runner, step executor, harness delegation, fixture context, reporting
guard, and return contract. An empty attribute list is an explicit opt-in, so
every existing declaration keeps its current test behaviour. A canonical
Markdown example inside the `rstest-bdd` crate is executed by rustdoc and
asserts that the generated binding ran the scenario and shared harness context
between steps.

## Constraints

- Existing `#[scenario]` and `scenarios!` declarations must continue to emit
  their current test attributes. The ADR-0008 precedence chain, the
  `TestAttributeHint` enum, and the `#[rstest::rstest]` fallback stay intact.
- `attributes = []` is accepted only on `#[scenario]`. `scenarios!` continues to
  reject it because generated module-level tests cannot be called by a doctest.
- Callable emission supports synchronous, parameterless, row-free scenarios
  only. Async signatures, function parameters (including fixtures), selected
  `Examples` tables, and test-wrapper attributes are rejected with
  source-spanned diagnostics.
- The empty list must remain distinguishable from an omitted `attributes`
  argument and from a policy path throughout parsing, diagnostics, and code
  generation.
- Callable emission must reuse the existing scenario runner: feature tracking,
  selector and tag handling, step scope and validation, harness API resolution
  and trait assertions, runtime reporting, and the unit or fallible return
  contract all remain.
- Shared policy diagnostics must still report unreadable manifests and
  non-canonical harness paths. Findings that reason about inferred or required
  test attributes are suppressed because callable emission intentionally emits
  none.
- No new dependency is added. The canonical example uses the existing
  `rstest-bdd-harness` development dependency and a local adapter defined in
  the fence.
- No Rust file may exceed 400 lines. Extend existing modules only where the
  added concern is cohesive; otherwise add a focused child module.
- Documentation follows the repository style guide: en-GB-oxendict spelling,
  prose wrapped at 80 columns, fenced code wrapped at 120 columns, and language
  identifiers on every fence.
- Completed historical ExecPlans are not edited.

## Tolerances (exception triggers)

The ExecPlan file itself is excluded from every size count.

- Files: more than 24 non-ExecPlan files changed in total; stop and escalate.
- Code: more than 900 net lines of Rust and test code; stop and escalate.
- Configuration: no configuration change is expected; more than 10 net lines
  of configuration requires escalation.
- Documentation: more than 500 net lines of documentation excluding ExecPlan
  files; stop and escalate.
- Interface: any public API change beyond the `attributes = []` syntax,
  `#[scenario]` documentation, and internal codegen plumbing requires
  escalation.
- Dependencies: any new dependency or feature change requires escalation.
- Architecture: any change to the ADR-0008 precedence chain or to the
  `HarnessAdapter` contract requires escalation.
- Iterations: if one test failure survives three focused fix attempts, stop and
  escalate with the failing command and log.
- Time: if a single milestone exceeds four hours, stop and report progress.

The budgets are estimates from surveying the affected modules: parser and
diagnostics (about 600 lines across six files), LSP parser and tests (about 400
lines), codegen and unit tests (about 500 lines), trybuild fixture and snapshot
(about 80 lines), doctest and feature fixture (about 180 lines), and guides,
ADR, and changelog (about 300 lines). No comparable completed ExecPlan measured
this exact surface; the closest recent plans are the harness-policy series,
which repeatedly underestimated documentation by about a third, so the
documentation budget carries proportional contingency.

## Risks

- Risk: rustdoc does not expose dev-dependencies to the doctest crate.
  Severity: medium. Likelihood: low. Mitigation: the first doctest run is an
  early milestone check; if the harness crate is unavailable, use the facade's
  exported runtime types and document the limitation before changing plan.
- Risk: the macro's generated feature-tracking item or harness resolution does
  not work in a doctest crate. Severity: medium. Likelihood: low. Mitigation:
  the existing `rstest_bdd::prelude` doctest already expands `#[scenario]` in a
  doctest, so the mechanism is proven; the new example adds only a callable
  emission branch.
- Risk: adding a `callable` flag to the shared policy diagnostics expands the
  exhaustive test matrix and causes broad churn. Severity: low. Likelihood:
  medium. Mitigation: suppress only the inference finding after `diagnose`;
  leave `PolicyInputs` and the state enumeration unchanged.
- Risk: the LSP parser and the macro parser drift. Severity: medium.
  Likelihood: low. Mitigation: add LSP indexing regressions for empty-list,
  non-empty-list, and `scenarios!` list forms, and keep the shared test names
  aligned with the macro diagnostics.
- Risk: the new Markdown example is treated as an unmarked tested fence or is
  reformatted by `mdtablefix`. Severity: low. Likelihood: medium. Mitigation:
  run `make markdownlint` and `make check-fmt`; the example lives outside the
  enforced `documentation_examples` regions.

## Progress

- [x] (2026-12-08 18:50Z) Reconnaissance, branch rename, session link, and
  initial ExecPlan draft completed.
- [ ] `EP-M1` Callable parsing, validation, codegen, policy-diagnostic
  suppression, and LSP indexing with focused unit tests.
- [ ] `EP-M2` Rustdoc-executed Markdown example, manifest-relative feature
  fixture, fallible-return regression, and trybuild outline diagnostic.
- [ ] `EP-M3` Users' guide, scenario API docs, design note, ADR-0031,
  changelog, and full repository gates.
- [ ] Ready pull request with CodeRabbit review cleared and CI green.

## Surprises & discoveries

- Observation: `crates/rstest-bdd/src/prelude.rs` already contains a doctest
  that expands `#[scenario]` and `scenarios!`, which is why the failure is a
  missing callable binding rather than a macro-in-doctest failure. Evidence:
  the doc example imports `rstest_bdd::prelude::*` and declares both macros.
  Impact: the new example can rely on macro expansion in rustdoc.
- Observation: the server crate has a separate parser for scenario-binding
  scopes. Evidence:
  `crates/rstest-bdd-server/src/indexing/rust/scenario_bindings.rs` parses
  `attributes` with `skip_value::<syn::Path>`. Impact: the empty-list syntax
  must also be taught there or indexing emits a malformed-binding warning.

## Decision log

- D1. Decision: accept `attributes = []` as the explicit callable opt-in.
  Rationale: it is visible to the macro, keeps the annotated name callable, and
  follows ADR-0008's rule that an explicit attribute selection overrides
  inferred defaults without changing the public `TestAttributeHint` enum.
  Date/Author: 2026-12-08, agent, following the approved issue plan.
- D2. Decision: support only synchronous, parameterless, row-free scenarios in
  callable mode. Rationale: it covers the reported doctest while leaving
  fixture injection, async execution ownership, and outline row selection with
  the existing test machinery. Rejecting the rest keeps the callable contract
  honest. Date/Author: 2026-12-08, agent.
- D3. Decision: suppress only the missing-attribute-policy finding for callable
  expansions, after the pure `diagnose` call. Rationale: manifest errors and
  harness-path warnings remain meaningful, while W002's claim about an inferred
  test attribute is false by construction. Date/Author: 2026-12-08, agent.
- D4. Decision: put the canonical example in
  `crates/rstest-bdd/src/docs/callable_scenario_example.md` and include it in
  `lib.rs` under `cfg(doctest)`. Rationale: the example is owned by the crate
  it documents, rustdoc collects it, and the named item allows a targeted
  doctest filter. Date/Author: 2026-12-08, agent.

## Outcomes & retrospective

Pending implementation. At completion this section records the observable
doctest transcript, the focused regressions, the full gate results, and any
remaining limitation.

## Context and orientation

The single-scenario macro lives in
`crates/rstest-bdd-macros/src/macros/scenario/`. `args.rs` parses arguments into
`ScenarioArgs`; `mod.rs` selects the feature scenario, validates steps, builds
diagnostics, extracts fixture parameters, and calls
`codegen::scenario::generate_scenario_code`. `diagnostics.rs` asks
`SharedPolicyDiagnostics` for the ADR-0008 findings. Code generation lives in
`crates/rstest-bdd-macros/src/codegen/scenario/`: `mod.rs` assembles the body,
`emit.rs` assembles the item, `boundary.rs` finalizes attributes and the GPUI
return adaptation, and `test_attrs.rs` owns the attribute resolver. Policy
diagnostics live in `codegen/policy_diagnostics/`; `mod.rs` resolves the shared
state and `model.rs` decides findings.

The runtime crate is `crates/rstest-bdd/`. Its `src/prelude.rs` doctest already
expands both scenario macros. Its development dependencies include
`rstest-bdd-harness`, `rstest-bdd-macros`, and `trybuild`. Integration tests
live under `crates/rstest-bdd/tests/`; trybuild fixtures live under
`tests/fixtures_macros/` and are staged by
`tests/trybuild_macros/staging/fixtures.rs`. Feature fixtures live under
`tests/features/`.

The language server is `crates/rstest-bdd-server/`. Its scenario-binding parser
at `src/indexing/rust/scenario_bindings.rs` extracts the feature target and
closed step-library scope for diagnostics and navigation. Its tests live beside
it in `scenario_bindings/tests.rs`.

Existing documentation entry points are `docs/users-guide.md`,
`docs/rstest-bdd-design.md`, `docs/contents.md`, and the ADRs under
`docs/adrs/`. The tested-living-documentation harness in
`crates/rstest-bdd/tests/documentation_examples/` extracts marked fences from
`docs/users-guide.md`, but the canonical example is loaded by rustdoc instead
so the published function binding itself runs.

The inspected base revision is `d170154dbfb81804b3832fd1f18bd2640bd32ae2`.
Focused commands use the stable toolchain from `rust-toolchain.toml` unless a
Make target selects another. Repository gates are `make check-fmt`, `make lint`,
`make test`, `make markdownlint`, and `make nixie`.

## Conformance basis

Upstream artefacts:

- GitHub issue #978, including the approved plan comment, inspected
  2026-12-08.
- ADR-0008, `docs/adrs/adr-0008-harness-led-attribute-policy-defaults.md`:
  explicit attribute selection overrides inferred defaults.
- ADR-0029,
  `docs/adrs/adr-0029-evidence-based-harness-and-policy-diagnostics.md`: only
  one diagnostic channel may speak for a configuration, and findings are
  decided once at the boundary.
- ADR-0010, `docs/adrs/adr-0010-feature-file-change-detection.md`: feature
  files remain tracked as Cargo rebuild dependencies.
- `docs/documentation-style-guide.md`: spelling, wrapping, and fence rules.

Named requirements:

- `REQ-empty-list`: `attributes = []` is a distinct third parser state and
  selects callable emission only on `#[scenario]`.
- `REQ-callable-contract`: callable emission emits no test attribute, keeps the
  annotated name callable, and reuses the existing runner and harness.
- `REQ-validation`: callable mode rejects async signatures, parameters,
  outlines, and test-wrapper attributes with source-spanned errors before
  fixture extraction and native warnings.
- `REQ-diagnostics`: manifest errors and harness-path warnings survive callable
  emission; attribute-inference findings are suppressed.
- `REQ-lsp`: the language server accepts and discards the empty list for
  `#[scenario]`, while path form stays valid and list form stays invalid for
  `scenarios!`.
- `REQ-doctest`: a rustdoc-executed Markdown example calls the generated
  function, observes the scenario effect, and fails if the call or binding is
  removed.
- `REQ-fallible`: a fallible callable scenario returns the user body error
  unchanged.
- `REQ-docs`: users' guide, API docs, design, ADR, and changelog explain the
  opt-in and its limits.

Trace links:

```plaintext
issue #978 -> REQ-empty-list -> EP-M1 -> macros::scenario::args::tests
issue #978 -> REQ-callable-contract -> EP-M1 -> codegen::scenario::tests::callable
issue #978 -> REQ-validation -> EP-M1 -> macros::scenario::callable
issue #978 -> REQ-diagnostics -> EP-M1 -> policy_diagnostics tests
issue #978 -> REQ-lsp -> EP-M1 -> server::scenario_bindings::tests
issue #978 -> REQ-doctest -> EP-M2 -> rstest-bdd CallableScenarioExample doctest
issue #978 -> REQ-fallible -> EP-M2 -> tests::callable_scenario
issue #978 -> REQ-docs -> EP-M3 -> users-guide and ADR-0031
```

## Verification plan

### Abstract model

Inputs are the macro arguments (path, selector, tags, harness, attributes,
libraries), the annotated function's signature and attributes, and the selected
feature scenario. The parser state for `attributes` is `Omitted`,
`Policy(path)`, or `Callable`. For callable state, emission is
`no test attributes + existing runner body`; otherwise emission is the existing
resolver output. Malformed inputs produce `syn::Error` values carrying a source
span. The observable result is the generated token stream and, in the doctest,
the exit status of the generated function.

### Invariants and lemmas

- `INV-distinct-states`: the three attribute-selection states never collapse;
  omission preserves the resolver, a policy path preserves ADR-0008, and only
  the empty list selects callable emission.
- `INV-no-test-attrs`: callable output contains no `#[rstest::rstest]`,
  `#[tokio::test]`, or `#[gpui::test]`, and no GPUI return adaptation.
- `INV-runner`: callable output still contains the feature metadata, step
  executor, scenario guard, harness delegation when requested, and the user
  body.
- `INV-reject`: every rejected callable configuration fails before codegen with
  an error spanned at the offending syntax.
- `INV-diagnostics`: callable expansions report manifest errors and harness-path
  W001 exactly as tests do, but never W002/W003/E001.
- `L-doctest`: if the doctest calls the generated function, the harness runs
  once and the steps observe one shared context; removing the call leaves the
  external run counter at zero and fails the assertion.

### Axioms (trusted, not verified here)

- `AXIOM-rustdoc`: rustdoc compiles Markdown fences included through
  `#[doc = include_str!(...)]` as doctests and makes the crate's development
  dependencies available to them. Verified by the focused doctest run.
- `AXIOM-rstest`: `#[rstest::rstest]` emits `#[test]` for a normal function.
  Documented upstream behaviour; this is why the opt-in exists.
- `AXIOM-cargo`: `CARGO_MANIFEST_DIR` points at the package root during doctest
  compilation. Verified by the focused doctest run and by the existing prelude
  doctest.

### Methods per obligation

- Obligation `INV-distinct-states`. Method: parameterised parser tests.
  Artefact: `crates/rstest-bdd-macros/src/macros/scenario/args/tests.rs`.
  Evidence: omitted, policy, empty-list, non-empty-list, and duplicate cases.
  Non-vacuity: every state is constructed and a non-empty list must fail.
- Obligation `INV-no-test-attrs` and `INV-runner`. Method: token-level unit
  tests over `generate_scenario_code`, including a first-party Tokio harness
  path and a fallible return. Artefact:
  `crates/rstest-bdd-macros/src/codegen/scenario/tests/callable.rs`. Evidence:
  assertions on rendered tokens; a negative control asserts ordinary emission
  still contains `rstest :: rstest`.
- Obligation `INV-reject`. Method: unit tests for the validation helpers plus a
  trybuild compile-fail fixture for an outline. Artefacts:
  `macros/scenario/callable.rs` tests and
  `crates/rstest-bdd/tests/fixtures_macros/scenario_callable_outline.rs` with a
  staged `.stderr` snapshot. Non-vacuity: each rejected input is exercised; the
  same fixture shape without callable emission passes elsewhere.
- Obligation `INV-diagnostics`. Method: focused policy-diagnostic tests that
  build a callable `ScenarioRequest` and assert the finding set. Artefact:
  `codegen/policy_diagnostics/tests/`.
- Obligation `REQ-lsp`. Method: parameterised server parser tests. Artefact:
  `crates/rstest-bdd-server/src/indexing/rust/scenario_bindings/tests.rs`.
- Obligation `L-doctest` and `AXIOM-rustdoc`. Method: executable doctest plus a
  focused doctest command. Artefact:
  `crates/rstest-bdd/src/docs/callable_scenario_example.md` and the
  `CallableScenarioExample` item. Evidence:
  `cargo test -p rstest-bdd --doc --all-features CallableScenarioExample`
  passes; removing the call or changing the item back into a test fails the run.
- Obligation `REQ-fallible`. Method: integration test that calls a callable
  scenario returning a custom error and compares the error. Artefact:
  `crates/rstest-bdd/tests/callable_scenario.rs`.

### Formal verification decision

No bounded model check or formal proof is warranted. The change is a syntactic
parser extension plus token assembly; the material risks are compilation and
diagnostic shape, which the token, trybuild, server, and doctest evidence above
discharge. Stronger methods would add no reachable state beyond the enumerated
parser and emission cases.

### Suggested BDD features

The repository already uses Gherkin for scenario behaviour. The canonical
fixture proposed for
`crates/rstest-bdd/tests/features/callable_scenario.feature` contains more than
one row-free scenario so the example must select by index; one scenario mutates
a harness counter and reads it back. The doctest, not a `#[test]`, is the
runner, because a test runner would hide the defect. Existing `rstest-bdd`
behavioural tests continue to exercise normal test emission.

## Plan of work

### `EP-M1` Callable parsing, validation, codegen, and indexing

Add `AttributeSelection` to `macros/scenario/args.rs` with `Omitted`,
`Policy(syn::Path)`, and `Callable { span }`. Parse an empty bracket pair as
`Callable`; reject non-empty lists. Add `macros/scenario/callable.rs` for
signature, parameter, attribute, and outline validation. Wire the flag through
`ScenarioConfig.is_callable` and branch in `boundary.rs` before
`generate_test_attrs_with_boundary`. Suppress the W002 finding for callable
requests in `policy_diagnostics/mod.rs`. Teach the server parser to accept and
discard the empty list for feature bindings and reject list forms for directory
bindings. Add unit tests at each boundary.

### `EP-M2` Executable documentation and compatibility regressions

Add `crates/rstest-bdd/tests/features/callable_scenario.feature` with at least
two scenarios. Add `crates/rstest-bdd/src/docs/callable_scenario_example.md`
containing one Rust fence: a local harness, step functions using
`#[harness_context]`, a callable `#[scenario(..., attributes = [])]`, and an
external assertion that the harness ran and the context changed. Include it in
`lib.rs` under `cfg(doctest)` as `CallableScenarioExample`. Add
`tests/callable_scenario.rs` with a fallible body error regression. Add a
trybuild compile-fail fixture and snapshot for an outline selected in callable
mode, and retain default, Tokio, GPUI, fixture, visibility, and outline
coverage.

### `EP-M3` Documentation and delivery

Update the users' guide argument table and add a callable-scenario subsection
linking to the canonical example. Extend the `#[scenario]` Rustdoc. Record
ADR-0031 and index it in `docs/contents.md`. Add a design-document subsection
and a changelog entry. Run the full gates, request CodeRabbit review, open the
draft pull request, and babysit it to equilibrium.

## Milestones and plateaus

- `EP-M1` outcome: focused macro and server tests pass; ordinary emission is
  unchanged. Requirements: `REQ-empty-list`, `REQ-callable-contract`,
  `REQ-validation`, `REQ-diagnostics`, `REQ-lsp`. Acceptance:
  `cargo test -p rstest-bdd-macros --lib --all-features` and
  `cargo test -p rstest-bdd-server --lib scenario_bindings`. Conformance: no
  public enum change, no dependency change, ADR-0008 precedence intact.
  Recovery: revert the milestone commit. Remaining: documentation evidence,
  doctest, fallible regression.
- `EP-M2` outcome: the rustdoc example executes the generated binding and the
  trybuild outline diagnostic is pinned. Requirements: `REQ-doctest`,
  `REQ-fallible`, plus retained compatibility coverage. Acceptance:
  `cargo test -p rstest-bdd --doc --all-features CallableScenarioExample`
  passes and the trybuild suite passes. Conformance: dev-dependency only, no
  new dependency. Recovery: revert the milestone commit. Remaining: guides,
  ADR, changelog.
- `EP-M3` outcome: documentation complete, ADR accepted, full gates green,
  pull request merged. Requirements: `REQ-docs` and all prior evidence.
  Acceptance: `make check-fmt`, `make lint`, `make test`, `make markdownlint`,
  `make nixie`, and CI. Conformance: trace links current. Recovery: revert the
  final commit if a gate regresses.

## Concrete steps

Working directory: the repository root inside the worktree.

```plaintext
Red: cargo test -p rstest-bdd-macros --lib --all-features scenario_args
Green: same command after parser and validation implementation
Red: cargo test -p rstest-bdd-server --lib scenario_bindings
Green: same command after the server parser change
Red: cargo test -p rstest-bdd --doc --all-features CallableScenarioExample
Green: same command after the doctest and feature fixture exist
Gate sequence: make check-fmt, make lint, make test, make markdownlint, make nixie
```

Capture long gate output with `tee` into
`/tmp/<action>-rstest-bdd-<branch>.out` and enable `pipefail`.

## Validation and acceptance

A reader can run the doctest command and observe the `CallableScenarioExample`
doctest pass. The doctest fails before the change because the generated
function is a test item and cannot be called; it fails after the change if the
call is removed because the run counter stays zero. The parser tests fail
before the change because `[]` is not a path. The server indexing regression
fails before the change because the empty list is malformed. The full
`make test` suite, formatting, lint, Markdown lint, and Mermaid validation pass
before review.

## Idempotence and recovery

Every step edits tracked files or creates new ones; rerunning a failed gate is
safe. The feature fixture and Markdown example are additive. If a test fails
three times for the same reason, stop and escalate with the command and log.

## Artefacts and notes

The expected doctest command is:

```plaintext
cargo test -p rstest-bdd --doc --all-features CallableScenarioExample
```

Expected result after implementation: one doctest runs and passes. Before
implementation, the same fence reports `error[E0425]` when it calls the
generated test function.

## Interfaces and dependencies

The internal parser type is
`crates/rstest-bdd-macros/src/macros/scenario/args.rs::AttributeSelection` with
`omitted`, `policy_path`, `is_callable`, and `span` queries. The internal
validation entry points are
`crates/rstest-bdd-macros/src/macros/scenario/callable.rs::validate_signature`,
`validate_attributes`, and `reject_outline`. `ScenarioConfig` gains
`is_callable: bool`. No public Rust type is added; the only public surface
change is the accepted syntax and its documentation. The canonical example uses
`rstest-bdd`, `rstest-bdd-macros`, and `rstest-bdd-harness`, all already
declared as development dependencies of `rstest-bdd`. No dependency versions
change.

## Revision note

- 2026-12-08: Initial draft based on issue #978, the approved CodeRabbit plan,
  ADR-0008, ADR-0029, and repository reconnaissance at `d170154d`.
