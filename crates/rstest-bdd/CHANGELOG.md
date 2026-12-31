# Changelog

## [Unreleased]

### Added (Unreleased)

- `#[scenario]` and `scenarios!` now lower each scenario to a
  `runner::ScenarioPlan` and execute it through `run_scenario` or
  `run_scenario_async`; the generated step loop, skip handler, and report guard
  are gone. Generated tests keep fixture setup, harness selection, outline
  values, Rust test return handling, and the final panic, and the runner's
  decision kernel (`engine/fold_kernel.rs`) is proved with Verus in
  `verus/scenario_fold/` with six seeded negative controls. See
  [ADR-0018](../../docs/adrs/adr-0018-parser-neutral-scenario-execution.md).
- Added one production runner-to-report conversion,
  `reporting::conversion::record_from`, and a non-exhaustive
  `reporting::ScenarioStatus::Failed(FailedScenario)` status. A record now
  carries the failure kind and the terminal invocation's optional path, line,
  and column; `ScenarioRecord::line()` is `Option<u32>`, and JSON, JUnit, and
  the diagnostics registry dump emit the failure fields and skip terminal
  coordinates. `FailureKind` gains an `EmptyPlan` variant (wire label
  `empty_plan`), so an empty-plan failure is distinct from an unclassified step
  failure. `record_from` refuses a plan other than the executed one: besides
  the source coordinates, it compares the outcome's private plan-label snapshot
  (scenario name, tags, and step-library scope) and each step's docstring and
  data table with the plan, and rejects a failure record naming another
  identity. It also refuses an empty plan even when a precondition also rejects
  it. `reporting::junit::counts` is the single suite-count mapping (pass
  `(1, 0, 0)`, ordinary skip `(1, 1, 0)`, forced skip `(1, 1, 1)` including a
  precondition skip forced by policy, failure or empty plan `(1, 0, 1)`).
  Generated scenario tests now publish through the conversion and route
  `skip_unless` rejections through the runner's precondition bridge; an empty
  plan rejected by a precondition panics with the empty-plan diagnostic rather
  than claiming `fail_on_skipped`. A scenario declared on an `async fn` without
  a harness records a pass only after its body completes, so a cancelled future
  publishes nothing. See
  [ADR-0044](../../docs/adrs/adr-0044-runner-to-report-conversion.md).
- Added the `Harness<'a, T>` and `HarnessMut<'a, T>` harness-context views.
  `Harness` is a `Copy` shared view over `&'a T`; `HarnessMut` is an exclusive
  view over `&'a mut T`. Both are re-exported from the crate root, and
  `rstest_bdd::prelude` carries both. A step parameter typed `Harness<T>` or
  `HarnessMut<T>` requests the scenario harness context without spelling
  `rstest_bdd_harness_context`; `Harness::new(&ctx)` and
  `HarnessMut::new(&mut ctx)` construct the views so a unit test can call such
  a step directly. A bare `#[from]` or `#[from(other_name)]` opts a parameter
  back into ordinary fixture injection. The `#[harness_context]` marker, the
  parameter-named spelling, and `#[from(rstest_bdd_harness_context)]` keep
  compiling unchanged for references and ordinary types; an owned foreign
  lookalike type ending in `Harness` or `HarnessMut` remains in the extractor
  stage, and the v0.7.0 migration guide records the alias migration. See
  [ADR-0041](../../docs/adrs/adr-0041-typed-harness-context-extractors.md).
- The step macros now classify typed harness-context extractors before
  `#[step_args]` and before the placeholder short-circuit, admit `_` only for
  an extractor parameter, and insert `'_` when the outer extractor lifetime is
  elided. Aliases and renamed imports are not recognized. Targeted compile
  errors report an extractor combined with `#[step_args]`, `#[harness_context]`,
  `#[datatable]`, or `#[from(rstest_bdd_harness_context)]`, an extractor
  written behind a reference, a placeholder binding, the reserved parameter
  names `datatable` and `docstring`, an unsized context, an explicit `'static`
  outer lifetime, and any non-`'static` lifetime (named or `'_`) inside the
  context type.
- A step signature that cannot hold its harness borrows is now a compile error
  rather than a run-time missing-fixture failure: at most one exclusive harness
  borrow and no shared borrow alongside it. The diagnostic is spanned at the
  earliest incompatible parameter and names both it and the first harness
  request. The decision is a pure kernel verified with Verus (properties T1–T5,
  six seeded negative controls, and a zero-trust audit); the proof lane is
  `.github/workflows/proofs.yml`, and `make lint` runs the bridge check that
  keeps the proof and the shipped kernel in step.
- Added non-unwinding skip routes so skipping works in builds compiled with
  `panic = "abort"` and with the Cranelift backend, where `skip!` aborts the
  process instead of recording a skip. `rstest_bdd::skipped("reason")` returns
  `Err(StepError::Skipped { .. })` from a `StepResult` step, and the generated
  wrapper maps it to `StepExecution::Skipped` without a panic.
  `#[scenario(skip_unless = predicate)]` evaluates a `fn() -> Result<(), E>`
  (`E: Display`) before any step and records the scenario as skipped when it
  returns `Err`. Both routes honour `fail_on_skipped` and `@allow_skipped`
  exactly as `skip!` does. See ADR-0036.
- The parser-neutral runner's failed and skipped outcomes now carry the
  frontend-supplied source identity. `ScenarioFailure` is opaque: branch on
  `site()` (`FailureSite::Step`, `FailureSite::ForcedSkip`, or
  `FailureSite::EmptyPlan`) and read `step_source()`, `skip()`,
  `scenario_path()`, and `scenario_line()`. `ScenarioOutcome` carries the
  plan's scenario identity on every status, and `terminal_source()` reports the
  terminal invocation's location. Rendered messages usually carry the step or
  scenario path, but an ambiguous-step message, a forced skip, and an empty
  plan carry no plan path; read the accessors for coordinates. See the users'
  guide section "Reading a failure's source identity" and the v0.7.0 migration
  guide.
- `StepContext::insert_value` now returns an `InsertOutcome` enum instead of
  `Option<Box<dyn Any>>`, distinguishing a recorded override (carrying any
  displaced previous override) from values dropped because no fixture matches
  the type (`NoMatch`) or because multiple fixtures match (`AmbiguousIgnored`).
  The previous `None` conflated all three cases. Use `into_previous()` where
  the old `Option` behaviour is needed.
- `StepContext::insert_value` is now a pure command for the ambiguity decision:
  it reports ambiguity only as `InsertOutcome::AmbiguousIgnored` and emits no
  ambiguity diagnostic. The new `StepContext::insert_step_return` wrapper
  performs the same insert and emits the localized ambiguity warning. The
  generated scenario runner and the parser-neutral runner call the wrapper, so
  runtime behaviour is unchanged.
- Redesigned `StepContext` borrowing to be guard-based (ADR-0012): borrow
  methods take `&self`, so one step can hold mutable guards for distinct
  fixtures concurrently — including mutable harness context plus mutable world
  state — without `E0499`/`E0502`. New `try_borrow` and `try_borrow_mut`
  methods return a typed `FixtureBorrowError` (`NotFound`, `TypeMismatch`,
  `AlreadyBorrowed`, `NotMutable`) instead of panicking on conflicting borrows;
  the `Option`-based borrow methods remain as conveniences. `FixtureRef`/
  `FixtureRefMut` are now opaque structs with `Deref`/`DerefMut` (their enum
  variants are no longer public), and `StepContext::get` serves shared fixtures
  only — read step-returned overrides through `try_borrow`/`borrow_ref`. The
  v0.6 thread-local GPUI workaround is superseded.
- Added `ExecutionError` enum for structured step execution failures, replacing
  string-encoded skip messages with proper error variants: `Skip`,
  `StepNotFound`, `MissingFixtures`, and `HandlerFailed`. Both `ExecutionError`
  and `MissingFixturesDetails` are publicly re-exported from the crate root.

  **Migration**: Import these types from the crate root rather than via the
  `execution` submodule:

  ```rust
  // Before (still works, but prefer the crate root)
  use rstest_bdd::execution::{ExecutionError, MissingFixturesDetails};

  // After (preferred)
  use rstest_bdd::{ExecutionError, MissingFixturesDetails};
  ```

- Added `assert_step_skipped!` and `assert_scenario_skipped!` macros to assert
  skipped steps and scenario records, reducing boilerplate in behaviour tests.
- `#[scenario]` fixtures passed by value are now registered mutably, so step
  functions can declare `&mut Fixture` parameters and mutate world state
  without interior mutability wrappers. A new `StepContext::insert_owned`
  helper underpins the change and keeps borrows scoped to a single scenario.

  ```rust
  #[derive(Default)]
  struct PredicateWorld { limit: usize, branches: usize }

  #[given("the branch limit is {limit}")]
  fn limit(world: &mut PredicateWorld, limit: usize) { world.limit = limit; }
  ```

  This aligns the runner with typical BDD "world" usage: plain structs, mutable
  steps, and compile‑time borrow checking instead of `Cell`/`RefCell` wrappers.

### Deprecated (Unreleased)

- Deprecated `lookup_step`, `find_step`, `lookup_step_async`, `find_step_async`,
  `lookup_step_async_with_mode`, `find_step_async_with_mode`, and
  `find_step_with_mode` in favour of `lookup_step_with_metadata` and
  `find_step_with_metadata`; callers should project the needed `Step` field.
  `find_step_with_metadata` now returns `Option<ResolvedStep>`.

### Removed (Unreleased)

- Removed the deprecated `encode_skip_message` and `decode_skip_message`
  functions and their `SKIP_NONE_PREFIX` and `SKIP_SOME_PREFIX` constants. Use
  the `ExecutionError::Skip` variant to signal a skip and
  `ExecutionError::skip_message()` to extract its optional message. See the
  v0.7.0 migration guide's
  [removal subsection](../../docs/v0-7-0-migration-guide.md#replace-encode_skip_message-and-decode_skip_message).

### Fixed (Unreleased)

- `Scenario Outline` display names now render each retained `Examples` row's
  placeholders, matching Gherkin's per-row scenario-name semantics. The
  rendered name is used in reports, harness metadata, and step-failure messages;
  `#[scenario(name = ...)]` still selects the declaration template.

### Known issues

- A rustc internal compiler error (ICE) on some nightly compilers affects
  macro‑driven scenarios using `&mut` fixtures. See
  `crates/rstest-bdd/tests/mutable_world_macro.rs` for the guarded regression
  test and `crates/rstest-bdd/tests/mutable_fixture.rs` for the underlying
  `StepContext` coverage. Tracking lives at
  `docs/known-issues.md#rustc-ice-with-mutable-world-macro`. The feature
  remains opt‑in and additive once the upstream fix lands.

### Performance

- Optimized data table conversion by caching parsed tables per step definition,
  reusing the cached rows across executions to avoid repeated string
  allocations for identical tables. (#50)

## [0.1.0-alpha4] - 2025-09-30

- Helper macros `assert_step_ok!` and `assert_step_err!` for concise assertions
  on `Result`-returning steps.

## [0.1.0-alpha3] - 2025-09-03

### Added

- Implicit fixture injection when parameter names match fixture names.
- `MissingFixture` variant in `StepError` to report absent fixtures at runtime.

## [0.1.0-alpha3] - 2025-09-02

### Added (0.1.0-alpha3)

- `MissingFixture` variant in `StepError` to report absent fixtures at runtime.
