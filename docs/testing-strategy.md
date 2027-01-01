# Testing strategy

This project uses both structural macro tests and semantic behaviour tests.
They serve different purposes and should not be substituted for one another.

Structural tests are appropriate when validating code generation details such
as compile errors, emitted attributes, or token-level transformations. They are
useful for macro internals, but they are intentionally close to the current
implementation shape.

Semantic behaviour tests assert runtime-observable outcomes instead:

- whether steps stop after a skip or failure
- whether step ordering matches the feature declaration order
- whether fixtures remain available across step boundaries
- whether panic and error messages preserve scenario context
- whether cleanup still happens when execution exits early

These assertions are more resilient to refactors in the generated step loop
because they validate the contract users observe rather than the exact tokens
that happen to implement it.

## Invariants to prefer

When adding scenario execution coverage, prefer tests that enforce invariants
like these:

- Skip propagation: a skipped step must halt later steps, preserve its message,
  and record any bypassed steps in diagnostics output.
- Step ordering: background, Given, When, Then, and outline/example execution
  must preserve declaration order.
- Error propagation: handler failures should surface feature path, scenario
  name, step index, and step context in the final panic message.
- Fixture lifecycle: mutable fixtures should survive cross-step borrows, values
  returned from one step should be available to later steps, and owned fixtures
  should still drop when a scenario fails.

## Recommended patterns

- Use real feature files plus `#[scenario]` or `scenarios!` so the runtime path
  matches production behaviour.
- Prefer event logs, counters, and final fixture assertions over token-stream
  inspection.
- For panic assertions, wrap scenario execution with `catch_unwind` or inspect
  Tokio `JoinError` panics, then assert on the rendered message.
- For skip assertions, inspect reporter output and, when diagnostics are
  enabled, assert against bypassed-step metadata from `dump_registry()`.
- For cleanup assertions, use lightweight RAII probes with `Drop` side effects
  rather than internal implementation hooks.

### `cargo-bdd` no-configuration baseline

`crates/cargo-bdd/tests/baseline_output.rs` compares process status and both
output streams against the captured no-configuration CLI contract. Its
`IsolatedConfigDirectories` fixture and assertion helpers have a narrow scope:

- **Ownership.** The fixture owns temporary HOME, XDG, Windows profile, and
  working-directory paths for this integration test. It is not general test
  infrastructure.
- **Permitted call sites.** The helpers are private to
  `baseline_output.rs`; use them only from its captured-output contract test.
- **Composition.** The fixture retains its `TempDir` while each child process
  runs, and the command helper clears the child's environment before setting
  the isolated discovery paths. Tests do not mutate the parent process
  environment.
- **Repository sweep.** `tests/invocation.rs` has an `IsolatedWorkspace` that
  also copies the binary and supports Cargo dispatch. It serves a different
  workflow, so the baseline-output helpers remain local rather than expanding
  that workspace fixture into a generic environment utility.

### LSP smoke-test synchronization

The language-server smoke tests exercise an asynchronous JSON-RPC process, so a
response can be interleaved with indexing notifications. A definition request
is valid only after the workspace index contains both the feature step and its
Rust implementation. Maintain this sequence in definition-navigation tests:

1. Complete the `initialize` handshake.
2. Save the feature file and wait for `textDocument/publishDiagnostics` for
   its exact URI.
3. Save the Rust step file and wait for `textDocument/publishDiagnostics` for
   its exact URI. Together, the two URI-matched acknowledgements establish that
   the feature index and step registry are ready for navigation.
4. Send `textDocument/definition` and receive its response by JSON-RPC id, so
   buffered notifications cannot be mistaken for the response.

The completion boundary is a protocol invariant, not a timing hint. Do not use
sleeps, assumed scheduling delays, or platform-specific branches to make these
tests pass. Setting `--debounce-ms 0` can remove an intentional debounce, but
cannot replace the indexing-completion wait.

## Good and fragile assertions

Good semantic assertions:

- "the trailing step did not run after `skip!()`"
- "the panic includes the failing step text and scenario name"
- "the `RefCell` fixture still contains the expected value in the scenario body"

Fragile structural assertions:

- "the generated loop contains a particular helper name"
- "the macro emitted tokens in a specific statement order"
- "the expansion uses a particular temporary variable layout"

The review discussion that led to issue `#395` is a concrete reminder that
documentation and runtime behaviour can drift independently of code shape.
Semantic tests are the backstop that keeps those contracts aligned.

## Test support infrastructure

Async semantic behaviour tests share a support module at
`crates/rstest-bdd/tests/common/async_semantic_behaviour_support.rs`. The types
and helpers below should be used instead of raw strings wherever assertions
require structured context. The workflow contracts have a second, unrelated
support module of their own, described under "Workflow-contract shell harness".

### Parameter structs

| Type                                                 | Purpose                                                                                                          |
| ---------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| `ScenarioRef<'a>`                                    | Bundles the scenario `name` and `feature_suffix` used in failure-context assertions.                             |
| `StepRef<'a>`                                        | Bundles the step `keyword`, `text`, `function_name`, and `handler_error` for failure-context assertions.         |
| `BypassedStepQuery<'a>` _(diagnostics feature only)_ | Bundles `scenario_name`, `scenario_line`, `step_pattern`, and `reason` for bypassed-step diagnostics assertions. |

Prefer struct-literal syntax at call sites so that each field is labelled and
the intent is clear:

```rust
assert_handler_failure_context(
    &message,
    ScenarioRef { name: ERROR_SCENARIO_NAME, feature_suffix: FEATURE_PATH },
    StepRef {
        keyword:       "When",
        text:          "a step fails with an error",
        function_name: "step_that_fails",
        handler_error: "deliberate failure",
    },
);
```

### Assertion helpers

| Function                                                                        | What it checks                                                                                                                                                    |
| ------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `assert_feature_path_suffix(actual, expected_suffix)`                           | Verifies that a file path ends with the expected suffix using `Path::ends_with`.                                                                                  |
| `assert_handler_failure_context(message, ScenarioRef, StepRef)`                 | Normalizes a panic message and asserts it matches a regex covering step keyword, step text, function name, handler error, feature path suffix, and scenario name. |
| `assert_bypassed_step_recorded(BypassedStepQuery)` _(diagnostics feature only)_ | Parses the diagnostics registry JSON and asserts a matching bypassed-step entry exists.                                                                           |

### Event and cleanup utilities

| Function                              | Purpose                                                                                                           |
| ------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `clear_events()`                      | Resets the per-thread event log; call at the start of every test that reads from it.                              |
| `push_event(event)`                   | Appends a string to the per-thread event log from within a step handler.                                          |
| `snapshot_events() -> Vec<String>`    | Returns a snapshot of the current event log without clearing it.                                                  |
| `reset_cleanup_drops()`               | Resets the per-thread drop counter; call before the scenario under test.                                          |
| `cleanup_drops() -> usize`            | Returns the number of times `CleanupProbe` has been dropped in this thread.                                       |
| `scenario_line(scenario_name) -> u32` | Reads the feature file and returns the 1-based line number of the named scenario; avoids hard-coded line numbers. |

### Thread-local state

All mutable state (`events`, `cleanup_drops`) is held in a single
`thread_local! { static TEST_STATE: RefCell<TestState> = ... }` binding.
Isolation is therefore per-thread; any test that reads from shared state must
call the corresponding reset helper before running its scenario. Tests that
mutate shared state must be annotated with `#[serial]` to prevent interleaving
with other tests on the same thread pool.

### Workflow-contract shell harness

`tests/workflow_contracts/lockfile_refresh_support.py` resolves a workflow
`run:` step the way the runner does and executes it against a recording `git`.
Whether a caller-controlled ref reaches the shell as script text or as data is
a runtime fact, so the contracts that pin the push step's text cannot answer it
on their own.

`example_working_dir(tmp_path_factory)` returns one scratch directory for one
generated Hypothesis example. Its scope and re-use policy:

- **Ownership.** It belongs to the lockfile-refresh harness. It is not a
  general scratch-directory utility, and a contract that simply wants a
  temporary directory takes pytest's `tmp_path` directly. A repository sweep
  before it was extracted found no existing equivalent: nothing else in
  `tests/` or `scripts/` builds a managed scratch directory, and the only other
  `mkdtemp` calls are inside docstring examples in
  `scripts/users_guide_links.py`.
- **Permitted call sites.** The contracts in
  `derived_fixture_lockfiles_test` that run a fragment once per generated
  example, and `lockfile_refresh_support_test`, which holds the helper to its
  guarantees. A contract that runs a fragment exactly once does not need it.
- **Composition.** It takes the session-scoped `tmp_path_factory` and nothing
  else, and is called once per example. Do not wrap it in a function-scoped
  fixture: a `@given` test acquiring one has to suppress Hypothesis'
  `function_scoped_fixture` health check, and that suppression then covers
  every function-scoped fixture the test ever acquires. Taking the factory
  directly is what lets the health check stay armed, so Hypothesis refuses the
  older `tmp_path`-plus-counter shape without a handwritten rule.

A Hypothesis property that starts a process takes `deadline=None`. The deadline
measures wall time per example, so on a property that shells out it asserts the
machine rather than the code, and any finite figure is one machine at one
moment.

## Cargo-spawning fixture-crate tests

Roadmap 10.3.3 introduced a distinct class of test: a fixture crate is copied
into the shared workspace `target/`, its manifest's relative path dependencies
are rewritten to absolute paths, and a nested `cargo` invocation is driven
against it with a controlled child environment. The following guarantees apply:

- The checked-in fixture is never mutated; all edits happen in the scratch
  copy, so a killed test is recovered by deleting the scratch directory.
- The child environment differs from the parent's only where cross-talk or
  stalls would result (`CARGO_MAKEFLAGS`, `CARGO_PKG_*`, and `CARGO_LLVM_COV*`
  stripped; `LLVM_PROFILE_FILE` redirected so nested coverage never merges into
  the parent's gated profile; `CARGO_TARGET_DIR` inherited or defaulted to the
  workspace target).
- Every nested `cargo` invocation runs under the harness's own wall-clock
  bound, and the binary is serialized against other cargo-spawning tests
  through the `cargo-spawning` nextest test-group.
- The regression suite's dep-info assertion is a direct filesystem check
  (rustc's `.d` file), deliberately _not_ mediated by the macros under test, so
  a macro bug cannot mask the regression it is meant to prove.
- Every nested `cargo` runs offline. The spawn says so itself with `--offline`
  (and `--locked` where it compiles) plus `CARGO_NET_OFFLINE`; Cargo applies
  the repository's `[env]` default to the spawns this repository does not
  construct; and the packages are present before the run because the fixtures
  are prefetched from their committed lockfiles. A test that needs a package
  nobody fetched fails at the start of the run, naming the fetch, rather than
  reaching the registry mid-test. [ADR-0030][adr-0030] is the decision record.

See `crates/rstest-bdd/tests/feature_rebuild_invalidation/` for the worked
harness and `docs/developers-guide.md` for the conventions.

[adr-0030]: adrs/adr-0030-offline-nested-cargo-test-contract.md

### Cold fixture builds belong to preparation, not to an assertion

A nested build's first run compiles its fixture's dependency graph. That work
is real, it is unavoidable on a cold target or a cold compiler cache, and it
says nothing about the behaviour the test asserts. Left inside a timed test
body it turns the test's deadline into a measure of cache warmth, which is how
`cargo-bdd::cli::list_steps_runs`,
`trybuild_macros::runner::step_macros_compile` and
`feature_addition_triggers_rebuild` each exhausted their configured limits
while passing in under a second once the graph was warm.

Each affected binary therefore names a preparation test alongside the timed
ones. `nested_fixture_preparation` compiles the fixture graphs and writes a
stamp inside the artefact directory; the timed tests gate on
`ensure_prepared_building`, and anything that only needs to know _whether_ the
tree is reusable calls the read-only `admit`, which builds nothing, writes no
stamp and takes no lock. Three properties make this a fix rather than a
deferral:

- **The stamp records what a cached build would have to match.** Two different
  things sit side by side in it, and they are recorded in different forms. The
  **fixture inputs** — the source roots the family derives from, plus the Cargo
  configuration files that apply to them — reach the stamp only as a hash: the
  caller supplies the roots, and what is stored is the digest over them. The
  rest is stored **in the clear**, escaped one field per line: the
  build-relevant environment variables, the toolchain identity (both Cargo's
  and the compiler's own `-vV`), and a variant label. That split is deliberate.
  A mismatch on a hashed input says only "the inputs changed"; a mismatch on a
  named field says _which_ variable or which toolchain changed, and that is the
  message a developer needs. Either way — changed compiler, changed feature
  set, changed fixture source, or a changed Cargo configuration file — the
  fingerprint moves, so preparation runs again rather than reusing artefacts
  that no longer correspond. The stamp lives inside the directory it describes,
  so evicting that directory evicts the claim of preparedness with it.
- **The preparation has a budget of its own, and the assertion keeps the one it
  had.** Under nextest the preparation test's `slow-timeout` is set in
  `.config/nextest.toml` to a figure sized for a cold compile; no timed
  assertion's budget was widened. A run that skips the preparation fails the
  timed test immediately, naming the command that prepares it, instead of
  spending its deadline on the build.
- **The assertions are unchanged.** The rebuild-invalidation tests still perform
  their own targeted rebuild and count what it recompiles, the trybuild suites
  still compile every fixture and compare diagnostics, and the CLI suites still
  assert on `cargo bdd`'s own output. Only the prerequisite compilation moved.

The timed CLI suite also reads its fixture's resolved graph from a record the
preparation writes beside the build stamp. `cargo tree` and `cargo metadata`
both take the shared package-cache lock, and on a development host shared with
other agents a lock wait can outlast the assertion's period while the
declaration it checks is perfectly valid. The preparation resolves both under
its own budget and caches them, keyed by the same input hash the stamp records,
the target and host selection the queries used, a digest of the build-relevant
environment, the resolved Cargo and compiler identities, and the contents of
every target specification the configuration names, so a source, lockfile,
target or compiler change stales the record together with the stamp. A
specification's contents always reach the record key; they reach the stamp only
when the specification lies inside the roots the stamp hashes. A hit is a local
file read under both runners; a miss under nextest is refused by name, while
plain `cargo test` resolves it live and stores the result. The record is
refused at publication and admission unless its closure is non-empty, its
metadata parses and resolves the fixture and every edge as a node, every
closure name is reachable from the fixture, and every package the effective
target resolves is in the closure. The record carries every target and its cfg
set, from `CARGO_BUILD_TARGET` and `build.target` merged as Cargo merges them:
an environment value replaces a configured string and joins a configured array,
only the extensionless configuration is read when both spellings exist,
higher-precedence array entries come later, and every relative specification
resolves from the configuration that defined the merged list. A `host-tuple`
placeholder resolves to the host, and a specification is canonicalized and
named by its file stem; a bare custom target's `RUST_TARGET_PATH` lookup is
hashed by content, with a relative entry resolved from the command's directory,
and every identity probe shares the operation's deadline. Admission refuses an
empty target selection and a node whose two dependency lists disagree. The walk
keeps each recorded target with the path it reached, so a child gated to a
different target is not required, and the closure must name the union of the
paths' selections. Optional edges are evaluated through the matched manifest
key, and build dependencies and proc macros are held to the recorded host cfg.
A package that is both a normal and a build dependency contributes both its
target and host units.

Preparation also runs under plain `cargo test`, lazily and behind a
process-wide lock, because `cargo-mutants` and a developer's single-test run do
not use nextest. `make prepare-nested-fixtures` names the same preparation
tests, in the configuration `make test` uses, for a filtered nextest run that
would otherwise skip them.

The filtered run must go through `make nextest-run`, which is the other half of
that policy. The preparation stamps the build-relevant environment, `RUSTFLAGS`
among it, and every timed test refuses a stamp composed under a different one.
A hand-typed `cargo nextest run` inherits `RUSTFLAGS` from the caller — unset
in an ordinary shell — so it computes a different fingerprint and refuses the
stamp the preparation has just written. Both commands are individually correct
and still fail to compose, which is a failure the stamp can report but not
explain: it names the environment as the cause without naming the value it
wants.

`make check-prepared-fixture-workflow` runs that pair end to end, as three
separate commands rather than one nextest inside another: the timed test
refuses an empty private target directory and names the remedy, the remedy
succeeds against that same directory, and the test then passes without
reporting a `Compiling` line. Requiring zero compiles is what separates a
prepared tree from a warm shared cache, which is how a bare pass could
otherwise be mistaken for one. It is a checker in the same sense as
`check-fixture-lockfiles`, not a leg of `make test`: it begins from an empty
target directory by design, so it pays a cold build every run. The daily hosted
workflow `prepared-fixture-workflow.yml` runs it, rather than every pull
request; dispatch it to qualify a candidate ref.

## Tested living documentation

A second new class of test executes fenced examples extracted from user-facing
Markdown (roadmap 10.3.3, Milestone 7, modelled on
[`netsuke`](https://github.com/leynos/netsuke)). Markers
(`<!-- tested-example: id -->`) key each executable example; enforcement is
regional, so the documentation cannot quietly acquire an untested example
inside an enforced section. The recipe in the users-guide's rebuild
invalidation section is the first such example and is executed end-to-end: it
is written into a fixture crate's `build.rs` and a behavioural test proves a
newly added `.feature` file is run. The rule of thumb: prose that must not rot
when executed — recipes, configs, commands — should be marked and consumed by a
test rather than duplicated.

## The cancellation-harness pattern

When the property under test is about what did **not** happen, a test that
drives the code to completion cannot witness it. Cancellation is the worked
case, and `crates/rstest-bdd/tests/runner_cancel.rs` is the reference
implementation: the run's future is polled by hand with `Waker::noop` until a
parked gate step reports it has been entered, then dropped, and the assertions
are on the residue — the gate's drop probe firing exactly once, and the scope's
cleanup guard still running. `block_on` would drive the future past the point
of interest, and a status assertion would be satisfied by a run that never
cancelled at all.

Three elements are load-bearing in any such harness, and omitting one leaves a
test that passes while proving nothing:

1. **A progress witness.** Record a counter inside the parked future's own
   `poll` and assert it non-zero _before_ the drop assertions. Without it, "no
   outcome was produced" holds trivially of a future that was dropped on its
   first poll.
2. **A bounded poll loop, not one poll.** `Waker::noop`'s `RawWaker` ignores
   `wake`, so polling only on a wake hangs forever. Loop until the gate reports
   entry, with a cap whose message says the gate is unreachable when it trips.
3. **A drop probe that cannot fire by accident.** The probe belongs to the
   parked future itself, not to the closure that builds it — a probe in the
   closure is dropped with the closure, and the post-drop assertion then holds
   whether or not the gate was ever reached. Assert zero before the drop as
   well as one after.

Keep the counters thread-local rather than `static`. Under `cargo test` each
test has a thread and under nextest each has its own process, so a `static` is
shared under the first and private under the second; the same file would be
correct under one runner and racy under the other. `#[serial]` also works and
is weaker: with no executor to move work, every poll happens on the asserting
thread.

Pair every cancellation case with a normal-completion control, so a harness
that cancels everything is caught rather than rewarded.

## Differential testing against a real `RefCell` oracle

The harness-borrow kernel is a pure function over `Option<HarnessAccess>`, but
the property it models is `std::cell::RefCell`'s. The suite keeps both sides
honest with an oracle in
`crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/signature_model.rs`:
it acquires the same borrows in parameter order on a real `RefCell`, holds
every guard, and reports the parameter at which the cell first refuses and the
first harness request it conflicts with. The kernel and the oracle are compared
on three layers.

- `tests.rs` (E1 and E2) compares them on every sequence of length zero to seven
  over `{None, Shared, Exclusive}` — 3,280 sequences — and on generated
  sequences up to length 256. It also renders every signature of length zero to
  three over the twelve spelling letters as real tokens, classifies them through
  `extract_args`, and compares the result with the oracle, checking the
  diagnostic's span and the two parameter labels it names. The E1 and E2
  enumerations also assert that both verdicts and every count class occur, so
  agreement cannot be vacuous.
- `signature_props.rs` (P1) repeats the classifier-plus-oracle comparison on
  generated signatures up to length sixteen, with explicit cases for a conflict
  beyond the eighth parameter and a conflict separated from its witness by
  ordinary parameters. A seeded deterministic sample of 256 signatures also
  tallies how often the generator reaches a conflict at parameter eight or
  later and one separated by three ordinary parameters, and fails unless each
  is at least 5% of the sample, so a narrowed strategy cannot pass vacuously.

The bounded enumeration is complete for the _model_, not for every possible
implementation. The real cell's behaviour depends only on the abstract state
`{Empty, Readers, Writer, Failed}`, and every state is reachable within two
acquisitions, so sequences of at most three over the three access values
exercise every transition from every reachable state (lemma L2′ in the
ExecPlan). E1's length-7 run is a superset of that transition-complete subset,
and E2's length-3 walk over the twelve spelling letters is exhaustive for the
finite spelling contract at that length. Neither is the argument that the
decision is correct: an arbitrary implementation can be wrong only on a long
input, such as a scan with a fixed window. Verus T1–T5 is that argument, and it
is unbounded in sequence length.

The six Verus negative controls under `verus/harness_borrow/negative/` are
manual controls in the sense the next section defines. They are not produced by
`cargo-mutants`: a mutation run over the Rust workspace cannot mutate the
proof's `spec.rs` or a ghost-gated contract in a way the Rust suite would
notice, and the proof runs outside Cargo. Each control is therefore committed
as a proof root: five replace exactly one item, and one is a vacuity probe.
Each records the fault it injects, the control name used by the ADR, and the
file-and-line region the analyser must report. `make verus-negative` requires
every control to fail in that region, so the controls are recorded and
mechanically re-run rather than described. They complement rather than replace
`cargo-mutants`: the production Rust suite still owes its negative controls to
a mutation run.

The scenario fold kernel has a second such proof tree, `verus/scenario_fold/`,
with the same six-control shape: a vacuity probe, four seeded faults in the
kernel (`terminal_of`, `first_terminal_index`, `resolve_skip_policy`,
`fold_harness_result`), and one seeded fault in the driver model
(`n5_spec.rs`). It is checked by the same `make verus-negative` and
`make verus-trust-audit` targets. Both trees are proof-level controls; the
kernel's Rust source is also in the scope of the next section's mutation run,
so a mutant of the kernel that survives the Rust suite is a finding about the
suite even though the proof would reject the same fault.

The scenario-fold proof establishes the status-level kernel contracts and the
abstract driver model `expected_prefix`. It does not model failure payloads
(message, error and source), prove the production driver loops, or compare its
`StepStatus`, `TerminalKind` and `FoldVerdict` declarations with the production
enums; those are inspected boundaries. The production `first_terminal_index`
call is the debug assertion in `assemble`, not the release dispatch transition.
Payload identity, driver correspondence, the registry lookup and the conversion
stay covered by the sequence properties, the reference interpreter, the
failure-context golden tests and the macro differential fixtures.
`scripts/verus_kernel_bridge_contracts.py` requires each fold kernel function's
exact verified postcondition body, so a weakened disjunction that still names
the contract is refused.

## Sequence properties, reference oracle, and macro differential

The runner's decision logic is checked from three directions.

- **Sequence properties** (`crates/rstest-bdd/tests/runner_sequence_props.rs`)
  generate plans and step-outcome traces and assert the runner's invariants:
  INV-1 (no invocation after a terminal runs), INV-2 (bypassed records are
  complete and ordered), returned-value visibility (INV-3), and no silent value
  drops (INV-12). The test-only reference interpreter
  `runner_sequence_props/oracle.rs` predicts status, step outcomes, skip and
  failure data, the action log, bypassed indices, and the harness fold from a
  plan and an arrangement without consulting the runner engine;
  `runner_sequence_props/runner_oracle.rs` compares both drivers field by field
  against it, with a non-vacuity witness check and a corrupted-run negative
  control.
- **Macro differential** (`crates/rstest-bdd/tests/macro_differential.rs`)
  runs the same vocabulary and policy features through callable `#[scenario]`
  bindings, `scenarios!` suites (full and tag-filtered), an outline with
  per-row tags, and blocking, awaiting, and refusing custom harnesses, and
  compares the resulting records and action logs with the oracle. The generated
  `scenarios!` cases and `#[scenario]` outline rows run under
  `DifferentialOracleHarness`, which compares each generated case's action log
  with the oracle prediction for its metadata scenario name; failing and
  unattributed-skip scenarios remain compared through the callable bindings
  because generating them would fail the suite (D37). It is the conformance
  check that roadmap 13.2.1 requires after the cutover: generated tests and the
  direct runner API must agree on step order, fixture errors, return
  propagation, skips, bypassed steps, and failures.
- **Base-worktree probe** (D38 in the issue #1144 ExecPlan) ran the branch's
  differential and cleanup suites in a detached worktree at base `d4458df0f`
  with a separate target directory; the differential and oracle suites and the
  passing destructor-panic scenarios matched the base, and the failing-scenario
  destructor panic reproduced base's process abort.
- **Hostile panic payloads**
  (`crates/rstest-bdd/tests/cleanup_panic_payload.rs`, unit tests in
  `panic_support.rs` and `execution::tests::unwind`, and D40 in the issue #1144
  ExecPlan) cover a payload raised with `panic_any` whose own destructor
  panics. Because an abort cannot be caught in-process, the generated-scope and
  failing-scenario cases run in child copies of the test binary and assert both
  that no abort occurred and that the expected failure or resumed message was
  reported. The boundary unit test is the red control: dropping the payload
  bare makes it fail with the hostile destructor panic.
- **Multi-poll cleanup** (`crates/rstest-bdd/tests/runner_multi_poll.rs` and
  `crates/rstest-bdd-harness-tokio/tests/multi_poll_cleanup.rs`) resume a
  suspending `async fn` step across several polls, assert one cleanup on
  completion, and keep a single-poll failure control so a harness that never
  suspends cannot pass vacuously. A step-returned override is dropped by scope
  cleanup while the context is still alive, so removing cleanup fails the
  assertion; a sibling negative control shows the deferred drop without a
  scope. The Tokio harness multi-poll test also returns an override and checks
  both override and fixture drops.

## Negative controls come from `cargo-mutants`, not fault injection

A test that asserts an invariant must be able to fail when the invariant is
broken. The cheap-looking way to establish that is to inject a fault by hand —
flip a branch, patch a constant, and watch the test go red — and it is not
evidence: the hand-edit is a different program from the one that ships, and it
is chosen by the same person who wrote the assertion.

`cargo-mutants` is the repository's source of negative controls because it
generates the fault from the source rather than from the tester's imagination,
and its survivor list is a _finding_ rather than a formality. A surviving
mutant is a specific claim that the suite would not notice a specific defect,
and it must be read and either fixed, or recorded with the reason it is
equivalent or out of scope. "The suite passes" is not a substitute: it says the
assertions hold, not that they can fail.

Two consequences follow for how coverage is reported. A mutation run over a
tree is evidence about the tests that were actually run against it, so the
survivor list is quoted rather than reduced to a score. And a mutation run that
finds no survivors in a file is only good news for the mutants the tool
generated, which is why the run's scope is named alongside its result.

For a narrow, deterministic property that a mutation run cannot reach cheaply,
a manual negative control is still acceptable — but it must be recorded as
such, with the fault it injected and the test that caught it, so a reader can
tell it apart from a generated one.

### Scenario-fold engine mutation run (issue #1144)

The scenario outcome decisions live in `crates/rstest-bdd/src/runner/engine/`
(`policy.rs`, `fold_kernel.rs`, `drive.rs`, `drive_sync.rs`, `drive_async.rs`,
`mod.rs`). `cargo-mutants 27.1.0` generated 66 mutants there: 25 in
`policy.rs`, 20 in `fold_kernel.rs`, 13 in `drive.rs`, 4 in `drive_async.rs`, 3
in `drive_sync.rs` and 1 in `mod.rs`. The mutants were run in place with
`--lib` plus the runner-relevant integration targets (`runner_sequence_props`,
`runner_sources`, `runner_wire`, `runner_multi_poll`, `parser_neutral_runner`,
`conversion_integration`, `macro_differential`, `modes`, `skip_parity`,
`completeness`, `skip_precondition_props`, `runner_panics`, `runner_cancel`,
`reporting_reporter` and `runner_instrumentation`). The nested-Cargo
`prelude_fixture` binaries were excluded from that selection because their
child builds exceed the 300 s test timeout while queued on a contended host;
the engine is reached by those targets only through the `rstest-bdd` lib, and
the scheduled `mutation-testing.yml` lane runs the workspace suite on hosted
runners, which is the compensating evidence for that exclusion.

Disposition of the 66 mutants:

- 42 caught by the selected suite: 41 on the first full pass and one more
  (`SkipPolicy::forced_failure -> false`) after the row table in
  `policy_tests/rows.rs` was added.
- 22 unviable: all `Default::default()` replacements for types that do not
  implement `Default`, rejected by the compiler before any test ran.
- 1 timeout: `fold_kernel.rs:144:15` `replace += with *=` in
  `first_terminal_index`. The mutant makes `index *= 1` never advance, so the
  loop does not terminate; it is an equivalent non-terminating loop, not a
  surviving defect, and no finite test can kill it.
- 2 missed on the first pass, both in the debug first-terminal assertion of
  `policy.rs`: `debug_terminal_matches -> true` and the release-mode stub
  `-> false`. A third survivor of the same function, `==` replaced with `!=`,
  was found when that function was re-tested. The release stub was deleted (the
  `debug_assert!` in `assemble` elides the call when debug assertions are off,
  so the single function needs no stub), and
  `policy_tests/assemble.rs::a_mismatched_terminal_trips_the_debug_assertion`
  is a `#[should_panic]` test that feeds `assemble` a terminal that does not
  match the recorded statuses. Re-running all three mutants for the function
  caught all three.

After the follow-up commits and the rebase onto #1143's updated head the tree
has 61 mutants: the deleted release stub removed one, the four tuple mutants of
`SkipPolicy::record` became one `Default::default()` mutant of
`SkipPolicy::into_record`, the `details.is_empty()` match guard moved into an
`if` whose two guard mutants disappeared, and the rebased `assemble_terminated`
adds one. The 61-mutant list was reconciled against the recorded runs on the
restacked engine tree: the engine directory is unchanged since the 66-mutant
run apart from the deleted release stub, the
`into_record`/`assemble_terminated` refactor, the `assemble` empty-plan `if`
rewrite, the `debug_terminal_matches` comment, and the two tests
(`policy_tests/assemble.rs` mismatch test and `policy_tests/rows.rs`
`into_record` assertion). Every one of the 61 has a recorded disposition:

- 36 caught: 31 carried over from the 66-mutant run, 2 caught in the
  `SkipPolicy::fail_on_skipped`/`forced_failure -> false` re-run, and all 3
  `debug_terminal_matches` mutants caught by the `#[should_panic]` mismatch
  test.
- 24 unviable: all `Default::default()` replacements for types without
  `Default` (the two new `into_record`/`assemble_terminated` mutants were
  confirmed unviable by a direct `cargo-mutants` run over those two).
- 1 timeout: `fold_kernel.rs:144:15` `replace += with *=` in
  `first_terminal_index`, the equivalent non-terminating loop above.
- 0 surviving mutants.

A full uninterrupted 61-mutant pass on the final head was started
(`/tmp/mutants-engine-1144-r9.out`) but stopped after the baseline because each
mutant build takes several minutes under the shared compile queue and exceeded
the background-run limit; the dispositions above come from the recorded runs
over the same engine code, not from that interrupted pass. The scheduled
`mutation-testing.yml` lane remains the compensating workspace-wide evidence.

The survivors and the changes that killed them are recorded in the issue #1134
comment "Issue #1144 verification evidence" and in
[the issue #1144 ExecPlan](../execplans/issue-1144-route-both-gherkin-macro-frontends-through-the-parser-neutral-scenario-runner.md).

## Assertion posture

This repository adopted `googletest` and `pretty_assertions` in roadmap 10.3.3
(ExecPlan Decision D1, previously unused anywhere in the workspace). Use
`assert_that!` / `expect_that!` and matchers where the assertion expresses a
property (`contains_substring`, `eq`, `is_true`, `len`, `each`), and
`pretty_assertions` where a structural-equality diff carries the value.
`expect_that!` (which aggregates several failures into one report) requires the
`#[gtest]` attribute; inside `#[scenario]`-generated bodies there is no
`#[gtest]` context, so step functions use the panic-mode `assert_that!`.
