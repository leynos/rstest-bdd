# Promote one runner-to-report conversion that preserves failures, skips and source identity (issue #1143)

This ExecPlan (execution plan) is a living document. The sections `Status`,
`Purpose`, `Definitions`, `Decisions`, `Plan of work`,
`Interfaces and dependencies`, `Verification plan`, `Progress`, `Decision log`,
and `Outstanding claims` must be kept up to date as work proceeds.

Status: IN PROGRESS. Branch
`issue-1143-promote-one-runner-to-report-conversion-that-preserves-failures-skips-and-source-identity`,
rebased onto `70d46eeae` (main owns ADRs 0042, 0043 and 0044, so this change's
ADR is ADR-0045). Approved by the user implicitly through the issue prompt; the
issue's acceptance and verification criteria are the working specification.

## Purpose

Issue #1143 is the reporting prerequisite of roadmap 13.2.1 (`docs/roadmap.md`,
"Change generated `#[scenario]` and `scenarios!` tests to construct plans and
call the synchronous or asynchronous runtime runner"). The Gherkin macros must
become a thin frontend over `rstest_bdd::runner`, but the reporting pipeline
cannot yet represent a runner failure, cannot represent a missing scenario
line, and has no production conversion from a `ScenarioOutcome` to a
`ScenarioRecord`. The conversion that exists (`reporting/conversion.rs`,
introduced by 13.1.1) is compiled only under `#[cfg(test)]`, returns a `Gap`
for every failure, and is asserted by signature alone. Generated tests build
their own records in the report guard and the skip handler, with a second
status classifier and a second skip-policy calculation.

After this change:

- `rstest_bdd::runner` is the canonical outcome model: an empty plan is a
  structured `EmptyPlan` failure in `status()`, `is_passed()`, the harness fold
  and every report; a `skip_unless` precondition rejection is a runner-issued
  precondition skip with no step index and no invocation coordinates, using the
  same resolved skip policy as a step skip.
- `rstest_bdd::reporting::conversion::record_from` takes a `ScenarioPlan` and
  its `ScenarioOutcome` and returns `Result<ScenarioRecord, ConversionError>`;
  it is the one production conversion. It is used by the generated-test
  publication seam and by reporter tests.
- `reporting::ScenarioStatus` gains an opaque `Failed(FailedScenario)` payload
  and becomes `#[non_exhaustive]`; `ScenarioRecord::line()` returns
  `Option<u32>`; `SkippedScenario` and `FailedScenario` carry the terminal
  invocation's path, line and optional column.
- JSON, JUnit and the diagnostics registry dump emit `failed` records with a
  failure kind and optional terminal coordinates, and skip terminal coordinates
  where known, retaining the existing keys. `cargo-bdd` reads old dumps, the new
  `failed` status, absent lines and optional fields, and omits missing
  location suffixes.
- Generated tests publish returned failures and skips exactly once, reconcile
  the `thread::panicking()` pass suppression with recorded failures, and route
  the `skip_unless` precondition rejection through the runner bridge and the
  same conversion.

## Scope and non-goals

- In scope: the canonical runner facts named above; the public conversion;
  the reporting status and record contract; JSON, JUnit and registry
  serialization; `cargo-bdd` reader compatibility; the generated-test
  publication seam and precondition bridge; property, reporter, unwinding and
  downstream-fixture tests; Kani and Verus evidence; documentation and the
  v0.8.0 migration guide; the public-API recording update.
- Out of scope: the full migration of the generated step loop (and of the
  outline loop) onto the runner drivers, entered step modes, fixture
  extraction, harness-borrow handling and the expanded-snapshot refresh. That
  is issue #1144, which depends on this change. Replacing the macro's per-step
  executor wrappers with driver calls is not required by #1143; the generated
  tests use the production conversion and status mapping through the
  publication seam instead.
- Out of scope: `#1117`'s frozen release and version files (the repo-level
  `docs/CHANGELOG.md`, `Cargo.toml` versions, release manifests). The crate
  changelog `crates/rstest-bdd/CHANGELOG.md` and
  `docs/v0-8-0-migration-guide.md` are the post-freeze development line and
  carry this change's notes.

## Definitions

- **Runner outcome**: `rstest_bdd::runner::ScenarioOutcome`, produced by
  `run_scenario`, `run_scenario_async`, or the precondition bridge
  `runner::precondition_skip`.
- **Plan**: `rstest_bdd::runner::ScenarioPlan`, built through
  `ScenarioPlanBuilder`; it now carries the closed `StepScope` as well as name,
  tags, source path, optional line, steps and `allow_skipped`.
- **Conversion**: `reporting::conversion::record_from`, the only production
  `ScenarioOutcome -> ScenarioRecord` projection.
- **Precondition skip**: a `skip_unless` rejection recorded before any step
  runs; the skip has no step index or invocation source and every planned
  invocation is bypassed.
- **Forced failure**: `forced_failure == !allow_skipped && fail_on_skipped` for
  a skip, computed once by the runner's resolved `SkipPolicy`.
- **Publication**: pushing one `ScenarioRecord` to the reporting collector.

## Decisions

- **D1 — Compatibility boundary.** `ScenarioStatus` gains `Failed` and is
  `#[non_exhaustive]` (a breaking change for exhaustive matches). The JSON
  schema keeps `passed` and `skipped` labels and adds `failed`; the record line
  is `Option<u32>` and serializes as `null` when unknown. Old `cargo-bdd`
  binaries cannot read `failed` or `null` lines from new dumps; producers and
  readers must be upgraded together within a workspace, and the migration guide
  documents the upgrade boundary. `cargo-bdd` reads both old and new dumps. The
  JSON `failed` object carries `kind` (`undefined`, `missing_fixture`,
  `assertion`, `panic`, `other`, `empty_plan`) plus optional `terminal_path`,
  `terminal_line`, `terminal_column`; `skip` gains optional `terminal_path` and
  `terminal_column` alongside `terminal_line`. The registry dump gains optional
  `failure_kind`, `terminal_path`, `terminal_line`, `terminal_column` and
  `line` becomes nullable. JUnit emits one `<failure type="kind">` element for
  a returned failure, keeps `<skipped>` plus the fail-on-skipped
  `<failure type="fail_on_skipped">` double element and the
  `(tests, skipped, failures)` counts table: pass `(1,0,0)`, ordinary skip
  `(1,1,0)`, forced skip `(1,1,1)` (including a precondition skip forced by
  policy), step failure / empty plan `(1,0,1)`. A forced precondition skip is a
  `Skipped` record whose `forced_failure` is true, not a `Failed` record; the
  table was reconciled on 2027-01-01 (see the Decision log) so that every
  reader, the Verus model and the Kani count harness agree with `junit::counts`.
- **D2 — What counts as a reported failure.** A step panic captured by the
  runner, a forced skip, an empty plan, and an undefined step are returned
  failures and are reported. A fixture error, a user-body error, an escaping
  unwind or a cancelled future has no runner outcome and is never reported as a
  pass. The report guard records a pass only when the generated body returns
  normally without unwinding and without a recorded outcome.
- **D3 — Precondition skip is runner-issued.** `Terminal::PreconditionSkip`,
  `ScenarioSkip::precondition` (`skip_index() == None`, `is_precondition()`),
  `FailureSite::ForcedPreconditionSkip`, and `runner::precondition_skip`.
  `ScenarioSkip::at()` still returns the step index for step skips and panics
  for a precondition skip; `allow_skipped()` and `forced_failure()` are
  computed by the same `SkipPolicy::resolve` used by both drivers.
- **D4 — Empty plans never appear as passes.** Both drivers assemble an empty
  plan as `ScenarioStatus::Failed` with `FailureSite::EmptyPlan`; `assemble`
  checks for an empty plan before it interprets any terminal, so a precondition
  rejection on an empty plan is still an `EmptyPlan` failure rather than a
  `Skipped` outcome. The fold retains its defensive empty check; conversion
  accepts a structurally valid empty-plan failure and refuses a hand-built
  `Passed` outcome with no steps.
- **D5 — Generated-test publication timing.** Returned step failures, empty
  plans, forced skips and permitted skips are converted and published once
  before the existing test panic or return. A pass is recorded only at the
  successful completion boundary: the guard commits on drop only when the body
  completed and `std::thread::panicking()` is false, so an escaping unwind,
  `#[should_panic]` user panic or abandoned harness future never records a
  pass. An explicit failure record is kept when a test panics (for example a
  `#[should_panic(expected = ...)]` failure scenario), and the guard's
  `recorded` flag prevents a second record. For a non-harness awaited
  (`async fn`) scenario the generated body passes its block into
  `__rstest_bdd_scenario_guard.complete(..)` so a future cancelled and dropped
  before completion never records a pass; the `StepDriver::pass_recording` rule
  is `OnDrop` only for the blocking driver and `OnCompletion` for `Awaited` and
  `HarnessSelected`. A non-fallible awaited block is wrapped in
  `(async #block).await` and the outcome is bound before the tail-position
  `complete` call, so a diverging user block does not trigger unreachable-code
  diagnostics and the awaited block cannot borrow the guard across the call.
  The fallible async wrapper marks `recorded` on `Err` before `complete` runs,
  so a returned error publishes nothing.
- **D6 — Reporter ownership.** `reporting::conversion` owns projection;
  generated code owns publication timing and harness presentation; JSON, JUnit
  and registry dump own serialization only. `reporting::junit::counts(record)`
  is the single count mapping.
- **D7 — Skip permission recorded is the plan's, not the ambient one.** The
  runner's `SkipPolicy` resolves an *effective* permission
  (`plan_allows_skipping || !fail_on_skipped`) that its drivers and outcome
  tests rely on (D10 of 13.1.1). The report cannot copy that effective value:
  it would make a record's `allow_skipped` change with the process
  `fail_on_skipped` setting rather than with the scenario's `@allow_skipped`
  decision, and the `skip_policy_matrix` and untagged-skip integration tests
  require the report to match the tag. Conversion therefore records
  `plan.allow_skipped()` and `skip.forced_failure()`, rejecting pairs the
  runner could not produce: a forced skip permitted by either side, or an
  outcome that denies a permission the plan granted. The plan remains
  authoritative for permission; the outcome for the forced-failure consequence
  and the terminal coordinates.
- **D8 — Precondition bypass diagnostics are recorded before publication.**
  The generated skip handler recorded bypassed steps for both step skips and
  precondition skips before the conversion moved publication into the runtime.
  The runtime owns the recording `context::precondition_bypassed`, exposed as
  `__macro_support::record_precondition_bypassed`; the generated `skip_unless`
  prelude calls it with the plan and rejection message before
  `finish_precondition`. `finish_precondition` itself reads no diagnostics
  registry state, so it stays a pure assembly and publication command; a direct
  caller outside generated code that wants bypassed steps dumped must call
  `record_precondition_bypassed` before publishing. The generated code
  therefore no longer duplicates the diagnostics shape while the publication
  seam remains free of registry reads (the Unit Architecture repair).

## Plan of work

### M1: Canonical runner facts and the public conversion

- [x] `reporting::ScenarioStatus::Failed(FailedScenario)` (non-exhaustive),
      `ScenarioRecord::line() -> Option<u32>`, `SkippedScenario` terminal path
      and column, `FailedScenario` accessors.
- [x] Promote `reporting::conversion` out of `#[cfg(test)]`, add
      `ConversionError` validation (identity, step count and correspondence,
      skip policy, forced-skip failure, empty-plan pass).
- [x] Runner: `ScenarioPlan::scope` and builder `.scope(..)`; drivers resolve
      steps in the plan's scope; empty plan assembled as `Failed` /
      `EmptyPlan`; precondition skip terminal, skip record and failure site.
- [x] JSON / JUnit / registry dump serialization; `cargo-bdd` reader and
      skipped views; `assert_scenario_skipped!` still rejects `Failed`.
- [x] Unit and integration tests for the above: runner and conversion unit
      tests, `reporting::conversion::tests::{policy,failure}`, reporter
      integration tests, source-neutral conversion integration tests, and the
      proptest decision-table oracle.

### M2: Generated-test migration onto the conversion and precondition bridge

- [x] Generated code builds the plan (`__macro_support::macro_plan`), calls
      the runner precondition bridge for `skip_unless`
      (`__macro_support::finish_precondition`), records every step through
      `__macro_support::MacroStepBridge` (absorb + runner `step_outcome`), and
      publishes via `__macro_support::publish_outcome` (the production
      conversion `record_from`). The skip handler and deferred failure handler
      publish once before panicking with the existing messages; the drop guard
      publishes a pass only at the completion boundary (`!recorded &&
      !thread::panicking()`, plus `completed` for harnesses).
- [x] Compile the macro tests, update expansion assertions/snapshots, and run
      the macro/runtime test suites. The step rows now carry their source line
      as a fifth tuple element (`macro_plan` no longer takes a separate
      step-line slice), so the four assembly snapshots were updated; the skip
      and failure integration targets and the conversion/macro unit tests pass.
- [x] Failure-context panic message preserved (English and French); the
      generated failure handler renders the canonical fold's site through the
      existing localized `__rstest_bdd_failure_context`.
- [x] Migrated callers list: the generated report guard pass path, the
      generated skip handler, the generated failure handler, and the
      precondition branch. Superseded: the generated `ScenarioStatus::Skipped`
      record construction, the duplicate `fail_on_skipped` calculation in the
      generated skip handler, and the generated pass record built from bare
      metadata fields.
- [x] Expanded-snapshot and trybuild fixtures updated where expansion changed
      (the four scenario assembly snapshots were updated for the five-tuple
      step rows; the `trybuild_macros` suite ran on the rebased head in hosted
      CI's Linux and Windows build-test jobs; `cancel_after_first_poll` gained
      the compile-fail fixtures `cancel_after_first_poll_requires_async` and
      `cancel_after_first_poll_requires_unit`).

### Notes on the chosen seam

The generated step loop still calls the macro's thin executor wrappers
(`execute_step` / `execute_step_async`), not the runner drivers, because
driving the runner synchronously/async from arbitrary generated bodies is issue
1144. The runner is nevertheless the only decider of what a step result means:
the loop delegates each result to `MacroStepBridge`, which applies `absorb` +
`step_outcome`, and the outcome is assembled by the runner's `assemble` and
converted by `record_from`. The skip signal keeps its existing generated path
(the executor returns `ExecutionError::Skip`), and
`MacroStepBridge::mark_skipped` records the runner skip terminal from the
plan's invocation source. `ScenarioOutcome::into_harness_result` supplies the
canonical fold used by the skip and failure handlers.

### M3: Validation, proofs and documentation

- [x] `proptest` decision-table oracle over plans, traces, policy combinations
      and missing coordinates (records, JSON, parsed JUnit, empty plans,
      inconsistent pairs).
- [x] Kani harnesses over the finite count kernel (`junit_counts_are_total`),
      the empty-plan guard (`an_empty_pass_is_not_converted`), and the heap-free
      decision kernel `reporting::conversion::decision::decide`
      (`conversion_decision_is_total`); Verus `verus/reporting/` sequence
      totals split into `spec.rs`, `totals.rs`, `lemmas.rs` and `witnesses.rs`
      (17 verified, 0 errors). The assembled-outcome policy matrix calling
      `record_from` on a symbolic plan is measured intractable under CBMC's
      heap model; the kernel split and its residual extraction gap, obstacle
      and compensating evidence are recorded below and in the developers'
      guide.
- [ ] `cargo-mutants` over the changed runner/conversion/reporting files with
      survivor dispositions: partially completed, with an explicit alternative
      for the remainder (see Outstanding claims). The completed run on
      `reporting/junit.rs` caught 4 of its 4 `counts` mutants (`(0,0,0)`,
      `(0,0,1)`, `(0,1,0)`, `(0,1,1)`); the run was interrupted by its wall-time
      cap while compiling its fifth mutant because other jobs held the shared
      compile queue. A diff-scoped sweep (`cargo mutants --list -D` against the
      PR diff with the scheduled workflow's exclusions) lists 335 mutants
      across 35 changed production files; the reduction of that run's
      `conversion/decision.rs` slice is recorded in Progress and the remainder
      is covered by the alternative in Outstanding claims.
- [x] Docs: design §2.6.5 reporting, ADR-0045 (renumbered from ADR-0042 after
      the rebase; the documentation-examples ADR on main keeps 0042 and the
      GPUI shims ADR on main keeps 0044), developers' guide, users' guide,
      v0.8.0 migration guide, crate changelog, `make update-public-api`
      recording.
- [x] Post evidence to #1134; `make check-fmt`, `make markdownlint` and the
      hosted CI and Proofs runs are green on the code-identical `ab640e8bf`
      (CI run 53266729381: lint, both MSRV jobs, published-gpui, all three
      build-test lanes, CodeScene; Proofs run 53266729368: Verus proofs and
      Kani smoke proofs). Local `make check-fmt` and `make markdownlint` pass
      on `c0dda2798`; the full local `make test` and `make lint` remain
      unrun on this host under compile-admission contention and the hosted
      lanes are their evidence.

## Interfaces and dependencies

- `crates/rstest-bdd/src/reporting/{status.rs,record.rs,conversion.rs,json.rs,junit.rs,mod.rs}`
- `crates/rstest-bdd/src/runner/{mod.rs,plan.rs,plan/builder.rs,engine/mod.rs,engine/drive.rs,engine/policy.rs,outcome/mod.rs,outcome/skip.rs,outcome/failure.rs,scope.rs,source.rs}`
- `crates/rstest-bdd/src/context/{macro_support.rs,outcome_publisher.rs,extractors.rs,mod.rs}`
- `crates/rstest-bdd/src/registry/{diagnostics.rs,library.rs}`
- `crates/rstest-bdd-macros/src/codegen/scenario/runtime/**`
- `crates/cargo-bdd/src/{registry/mod.rs,cli.rs,output/mod.rs}`
- Kani: `tools/kani/VERSION`, Makefile targets, harness in
  `crates/rstest-bdd/src/reporting/conversion/kani.rs` (or sibling).
- Verus: `verus/reporting/{main.rs,spec.rs,...}`, Makefile proof root.

## Verification plan

- `proptest` oracle: model a plan of 0..=N invocations, a trace of step
  outcomes (pass, skip with reason, fail with each failure kind, panic), a
  policy pair `(allow_skipped, fail_on_skipped)`, and optional scenario line,
  step line and step column. The oracle computes the expected status, failure
  kind, coordinates and JUnit counts independently of the production mapping.
  Assert emitted record fields, JSON document, parsed JUnit children and counts.
- Kani (as delivered): `junit_counts_are_total` crosses a symbolic status
  shape (passed, skipped with symbolic `allow_skipped` and `forced_failure`,
  failed) and asserts the documented `(tests, skipped, failures)` counts;
  `an_empty_pass_is_not_converted` asserts a zero-step pass is refused as
  `ConversionError::EmptyPlan`; `conversion_decision_is_total` compares the
  production decision kernel against an independently written decision table
  (`reporting/conversion/kani/expected.rs`) over symbolic plan permission,
  effective skip permission, forced flag, failure site, failure kind (all six
  variants), step count and failure index `0..=3`, asserting the exact
  `Decision` including the output `allow_skipped` and `forced_failure` flags
  and the preserved failure kind, or the exact typed refusal code for every
  inconsistent shape. The wider `report_policy_matrix` calling `record_from` on
  a symbolic `ScenarioPlan` was measured intractable under CBMC's heap model
  (see Outstanding claims) and retired in favour of the kernel harness plus the
  property oracle.
- Verus: `verus/reporting/spec.rs` models the status/count table,
  `totals.rs` defines the sequence totals, `lemmas.rs` proves the table lemmas
  and sequence laws, and `witnesses.rs` pins their exact values on concrete
  suites, tied to the Rust mapping by a case table checked by a Rust test over
  the same terminal classes. The nat/usize connection and realizable bounds are
  stated in `spec.rs`.
- Mutation: `cargo-mutants` restricted to the changed production files.

## Progress

- 2026-12-31: baseline recorded in `/tmp/rsbdd-base`
  (`cargo test -p rstest-bdd --all-features --lib`: 238 passed). M1 code in
  progress.
- 2026-12-31: M1/M2 landed in commits `7a781adce`, `5817cbcb3`, `d7ea825aa`,
  `a6d385106`. Runner unit tests and macro unit tests pass; the skip
  integration targets (`skip`, `skip_policy_matrix`, `skip_parity`,
  `skip_without_unwinding`, `skip_without_unwinding_untagged`,
  `skip_precondition_props`) pass after D7 moved the recorded permission to the
  plan and D8 restored the precondition bypass record.
- 2026-12-31: new conversion child tests (`reporting::conversion::tests::policy`
  and `::failure`), reporter integration tests (`tests/reporting_reporter.rs`),
  and source-neutral conversion integration tests
  (`tests/conversion_integration.rs`) added; the conversion's forced-skip
  failure arm gained the permissive-plan rejection that the new test exposed.
  Library unit tests: 254 passed.
- 2026-12-31: Kani harnesses verified: `junit_counts_are_total` (1.9 s) and
  `an_empty_pass_is_not_converted` (1.3 s), both `VERIFICATION:- SUCCESSFUL`.
  `report_policy_matrix` and the assembled-outcome step harnesses were measured
  intractable: CBMC unwinds `slice::to_vec`/`drop_glue` on the symbolic-length
  `Vec<String>`/`Vec<Cow>` heaps that `record_from` and `ScenarioPlan` own,
  past 300 iterations holding gigabytes, without reaching the property. They
  were retired; the proptest oracle and unit tests cover that path, and the
  developers' guide records the obstacle and compensation.
- 2026-12-31: proptest decision-table oracle committed (`8d2782c14`), 8 tests
  over real runner traces, policies, missing coordinates, empty plans,
  precondition skips, inconsistent pairs, JSON and parsed JUnit. Verus
  reporting root `verus/reporting/main.rs` added: 14 verified, 0 errors under
  the pinned release's bundled Z3; negative controls N6/N7 fail at their seeded
  lines. Kani harness module `reporting/conversion/kani.rs` added behind
  `cfg(kani)`, with `tools/kani/VERSION`, Makefile targets, contract tests and
  the `kani-smoke`/`kani-nightly` jobs.
- 2026-12-31: rebased onto `4ba7d0610` (main claimed ADR-0042, so the
  conversion ADR is ADR-0045 and is referenced as such from the design,
  changelog, users' guide and contents). The rebase pulled in the workspace
  `missing_errors_doc` deny and the `check_doc_examples.py` lint step; the
  branch was brought into line with those and the other new clippy/Whitaker
  lints (panic docs on the publication seam, five-tuple step rows carrying the
  step source line, `convert_failed` helper split, no panic-closing
  `unwrap_or_else` in the property oracle). `make check-fmt`,
  `make markdownlint`, `make nixie`, the scoped Whitaker suite on `rstest-bdd`,
  the macro lib suite (946 passed), the reporter/property/conversion
  integration targets (7 + 8 + 5 passed),
  `cargo test -p rstest-bdd --doc --all-features` (139 + 2 passed) and
  `pytest scripts/tests` (1,140 passed) pass.
- 2026-12-31: the first workspace nextest pass on `4ef04b739` found two
  failures: a `cargo-bdd` output property that assumed a suppressed line could
  never equal a `path:line` spelling (a generated `/N.feature` path can), now
  fixed in `333ec9e01`; and `nested_fixture_preparation`, which needs
  `make prepare-nested-fixtures` on the rebased tree (the fixture graph cache
  stamp predates the rebase).
- 2026-12-31: the continue-on-failure workspace nextest pass on `814fcbcd4`
  ran 3,730 of 4,086 tests: 3,729 passed, 1 recorded failure (not reproduced in
  the log tail; the running process was stopped by the background command
  limit), and 356 were not run, including the
  `rstest-bdd::trybuild_macros::preparation::nested_fixture_preparation` test
  whose nested trybuild preparation was still running at 2,856 s when the run
  was terminated. The other three nested-preparation tests passed. The trybuild
  macro fixtures therefore need a dedicated preparation and suite run before
  the PR is marked ready.

- 2026-12-31: CodeScene advisory findings on the branch were addressed locally
  (`cs delta origin/main` reports no issues): the guard generator was split
  into struct/core/access helpers, `macro_plan` now takes one `MacroPlanSpec`
  struct, `SkipPolicy::into_record` replaced a boolean-pair tuple, `assemble`
  was reduced to one termination helper, the conversion child tests use an
  `rstest` table, `junit_parse` and the JSON/JUnit oracle assertions were
  decomposed, and the conversion-integration tests share grouped assertions. The
  `harness_extractor_foreign_type` trybuild snapshot was refreshed for the
  moved sealed `HarnessView` trait in `context/__macro_support.rs`.
- 2026-12-31: rebased onto `5327f0192`, which normalizes wrapper-redirected
  trybuild target roots (#1010). The Makefile conflict between main's
  `yamllint`/`actionlint` targets and this branch's Kani targets was resolved
  by keeping both sections; `scripts/tests/test_kani_makefile_contract.py` and
  `test_verus_makefile_contract.py` pass (24 passed). `make check-fmt`,
  `make markdownlint`, `make nixie`, the Clippy and rustdoc steps of
  `make lint`, the scoped Whitaker suite on `rstest-bdd` (after the
  `junit_parse` module split for the 400-line module limit), `make lint-python`
  and the nine repository script checks pass on the rebased tree; the reporter,
  property and conversion-integration targets pass (7, 8, and 5) and the macro
  lib suite passes (946). CodeScene reports the check green on the rebased head.
- 2026-12-31: the nested-fixture preparation on the rebased tree passed four
  of seven families (cargo-bdd, feature-rebuild-invalidation, prelude, and
  trybuild-macros, whose stamp is present) before the background command budget
  ended; the gpui family was SIGTERMed while compiling. The local
  `runner::step_macros_compile` nextest selection was also interrupted by the
  two-hour background limit while trybuild compiled the 100 fixture crates
  behind the shared compile queue (the fixture directory grew to 100 entries
  and the `wip/` directory was empty). The trybuild fixtures are therefore
  verified via CI, where the warm preparation is not contended; the refreshed
  `harness_extractor_foreign_type` snapshot pins the
  `context/__macro_support.rs` rename.
- 2026-01-01: rebased again onto `b70efb1a5` (main added ADR 0043 for the
  capability-scoped preparation filesystem access, so this branch's ADR is
  renumbered to ADR-0045 across the design, changelog, contents and ExecPlan).
  The `docs/contents.md` conflict kept both ADR entries under distinct keys
  (`adr-0043` for main's, `adr-0045` for this branch).
- 2026-01-01: no `pull_request` CI run had been dispatched for the earlier
  heads because the pull request was in a merge conflict with `main`
  (`mergeable: CONFLICTING`), which stops GitHub creating the test merge ref.
  After the rebase the pull request reports `MERGEABLE` and a push without the
  `[skip ci]` marker (`a34c5d2a0`) dispatched both the CI and Proofs workflows
  on the head.
- 2027-01-01: the first CI run on `beed71561` passed Verus, lint,
  published-gpui, both MSRV jobs and CodeScene, and failed three jobs:
  - Linux `build-test` stopped at markdownlint with MD004 (`+` at the start of
    a wrapped ExecPlan line, now reworded); all later steps were skipped, so
    the suite was not exercised.
  - Windows `build-test` failed `runner::step_macros_compile` on one of 117
    fixtures: `ui_macros/harness_extractor_sealed.stderr` still named
    `src/context/extractors.rs`; the snapshot now matches
    `src/context/__macro_support.rs` and the moved `Sealed` impls.
  - Proofs `Kani smoke proofs` failed in `Install Kani` with a SHA-256
    mismatch for `kani-verifier-0.68.0-x86_64-unknown-linux-gnu.tar.gz`.
    `cargo-quickinstall` republished that archive on 2026-12-14 (actual digest
    `c258e108…`, pinned `26d0c41b…`), so `rust-prover-tools`' prebuilt
    install refuses it. The pin is now `tools/kani/VERSION` 0.67.0 and
    `tools/rust-prover-tools/REF` `74b3faf341` (the shared action's default
    revision), which serves the 0.67.0 frontend from the immutable hosted
    release `kani-frontend-0.67.0-r1`; the workflow's three
    `prover-tools-sha` pins match.
- 2027-01-01: with the 0.67.0 pin installed through `make install-kani`
  (`cargo kani 0.67.0`, CBMC 6.11.0), `make kani-check` passes and `make kani`
  verifies `junit_counts_are_total` (1.37 s) and
  `an_empty_pass_is_not_converted` (1.73 s): two harnesses, zero failures. The
  verification of the same head also re-ran `make verus` (43 + 14 verified, 0
  errors), `make verus-negative` (all eight controls matched, including N6 and
  N7) and `make verus-trust-audit` (zero trusted items). `.cache/kani/` is
  ignored beside `.cache/z3/`.
- 2027-01-01: on `93f041bbb` the Linux, both Windows, lint, published-gpui,
  MSRV, CodeScene, Kani smoke and Verus checks were green except the Linux
  feature-off step, which compiles `rstest-bdd` without `diagnostics` under
  `-D warnings` and rejected `failure_kind_label` as dead code because its only
  callers (JSON, JUnit, registry dump) are feature-gated. The helper and its
  re-export are now gated on `diagnostics`;
  `cargo check -p rstest-bdd --all-targets --no-default-features` and the
  default-features lib check both pass under `-D warnings`.
- 2027-01-01: on `9b56835bb` the Windows strict lane failed the property
  `relabelled_plans_supply_the_records_labels`: shrinking found a generated
  relabel where the new name equalled the old, so the property's
  `scenario_name != old_name` assertion failed. The property now filters the
  paired name on the strategy (the name includes the original), so the
  assertion stays meaningful; 40 repeat runs and a 1,000-case local run pass,
  and Clippy is clean on the target.
- 2027-01-01: `78188aeb6` added `crates/rstest-bdd/src/reporting/conversion.rs`
  to both event filters in `.github/workflows/proofs.yml` and to the Kani
  Makefile contract test's required paths.
- 2027-01-01: the CodeRabbit assessments `1143-EP-20270101-1` and
  `1143-PROOF-20270101-1` on head `be7ec5ee4` were answered: empty-plan
  precedence moved into `assemble`, per-step identity validation added to
  `record_from`, awaited non-harness completion moved to
  `PassRecording::OnCompletion` with a `complete(..)` call before the guard can
  drop, the count table reconciled, the proof path filters extended, the Kani
  decision kernel split and harnessed, and the Verus proof restructured with
  stronger controls. Kani `conversion_decision_is_total` (167 checks, 0 failed,
  0.82 s after decomposing the harness for CodeScene) and the re-bounded
  `an_empty_pass_is_not_converted` both verify under Kani 0.67.0 / CBMC 6.8.0;
  Verus reports 17 verified, 0 errors, and `make verus-negative` matches all
  eight controls. The harness decomposition, the `TokenAssemblyContext` literal
  construction (dropping its five-argument constructor), the
  `generate_block_tail` helper, the `PlanSpec::invocation_at` helper and the
  `pair_for` decomposition leave `cs delta origin/main` with no issues. One-off
  mutation checks: removing the `completed` condition from the guard's pass
  predicate fails both cancellation tests (the step test through the
  conversion's step-count refusal), and returning `Decision::Passed` for
  `FailureShape::EmptyPlan` fails `conversion_decision_is_total` with "a failed
  outcome must convert to a failed record or a typed error".
- 2027-01-01: `cargo clippy -p rstest-bdd --tests --all-features -- -D warnings`
  initially rejected the awaited completion tail: a diverging user block
  followed by `complete(..)` produced an unreachable call, and wrapping the
  block in a closure tripped the `fallible_scenario` async borrow check. The
  non-fallible awaited block is now `(async #block).await`, with the outcome
  bound before a tail-position `complete` call; the macro codegen tests were
  updated for the new expansion shape.

- 2027-01-01: addressed the `1143-EP-20270101-1` (PR #1166) and
  `1143-PROOF-20270101-1` (PR #1166) reassessment findings. Conversion now
  compares the outcome's private plan-label snapshot (scenario name, tags, and
  step-library scope, shared through `Arc` in `runner/plan_labels.rs`) and each
  step's docstring and data table with the plan, and rejects a failure record
  naming another identity; `validate_identity`, `validate_steps` and
  `outcome_shape` moved to `reporting/conversion/validate.rs`. `FailureKind`
  gains `EmptyPlan` (wire label `empty_plan`), preserved through
  `decide_failed`, JSON, JUnit and the registry dump. `finish_precondition`
  panics with the empty-plan diagnostic for `FailureSite::EmptyPlan` rather
  than the `fail_on_skipped` skip message and is covered by a new
  `tests/precondition_bridge.rs` binary. `conversion_decision_is_total` was
  rewritten to compare against an independently written decision table over
  every status shape, failure site, failure kind and policy combination; the
  refusal detail comparison uses an explicit constant-bound byte loop because
  CBMC lowers symbolic-length `memcmp` unboundedly. Kani 0.67.0 / CBMC 6.8.0:
  `conversion_decision_is_total` 78 s, `an_empty_pass_is_not_converted` 8.2 s,
  `junit_counts_are_total` 1.7 s, 3/3 successful. #1180 opened for the
  extraction-proof gap, and the developers' guide, ADR-0045, design, users'
  guide, migration guide and changelog are updated; the recorded public API
  surface gains `FailureKind::EmptyPlan`.

- 2027-01-01: addressed the `1143-ISSUE-20270101-1` (PR #1166) reassessment
  finding that a paired plan with the other `allow_skipped` permission could
  relabel a permitted skip when `fail_on_skipped` is off. `ScenarioIdentity`
  now carries a private `BoundPlan` pairing the shared `Arc<PlanLabels>` with
  the executed plan's own `allow_skipped`, and `labels_mismatch` compares the
  permission before the label snapshot, returning `"scenario allow_skipped"`. A
  unit test (`a_plan_with_the_other_skip_permission_is_refused`, with
  `fail_on_skipped = false`) and the proptest `PlanPermission` pair cover the
  refusal. Storing the flag inside the `Arc<PlanLabels>` payload made CBMC
  unwind `memcmp` over a symbolic length past 3,000 iterations in the Kani
  empty-pass harness; keeping it beside the `Arc` restores the bounded proof.
  Kani 0.67.0 / CBMC 6.8.0 on the resulting tree:
  `conversion_decision_is_total` 164 s on a loaded host (78 s on the earlier
  run), `an_empty_pass_is_not_converted` 8.4 s, `junit_counts_are_total` 1.9 s,
  3/3 successful. Docs updated for the bound-plan snapshot and the measured
  Kani layout sensitivity.

- 2027-01-01: addressed the `1143-EP-20270101-2` finding that an empty
  generated scenario could publish its `EmptyPlan` failure and still pass the
  harness. The report guard's completion boundary now calls the hidden
  `__macro_support::publish_completion`, which converts and publishes the
  assembled outcome once and then folds it through `into_harness_result`; an
  empty plan panics with the shared empty-plan diagnostic after publishing its
  single failed record. `guard_drop_impl` passes `&self.plan`, and the
  precondition bridge shares the same `panic_empty_plan` helper. The four
  assembly snapshots are regenerated for the `publish_completion` token stream.
  `tests/empty_scenario_failure.rs` and its new feature file cover the blocking
  and awaited drivers: each fails the harness and publishes exactly one
  `FailureKind::EmptyPlan` record with the scenario document and no terminal
  coordinates. The precondition bridge still covers the precondition-rejected
  empty plan, and `record_from`'s `ConversionError::EmptyPlan` guard is
  unchanged, so the Kani harnesses are unaffected.

- 2027-01-02: addressed the `Testing (Compile-Time / Ui)` pre-merge warning on
  the rebased head by covering both rejection branches of the test-only
  `rstest_bdd_test_macros::cancel_after_first_poll` attribute. The new
  compile-fail fixtures `cancel_after_first_poll_requires_async` and
  `cancel_after_first_poll_requires_unit` live under
  `crates/rstest-bdd/tests/fixtures_macros/` and are queued by
  `run_failing_macro_tests`; their `.stderr` snapshots were produced by the
  repo-pinned trybuild 1.0.122 in a minimal stand-in crate laid out with the
  same relative fixture paths, and match byte-for-byte. The secondary DocString
  `docstring_diagnostic` note belongs to `main` (#1160), not this diff:
  `parsing/feature/io.rs` and its fixtures are absent from the PR's diff
  against main, so it needs no change here.

- 2027-01-02: addressed the refreshed `User-Facing Documentation` pre-merge
  warning that the v0.8.0 migration guide did not signpost the empty-scenario
  behaviour change. Section 8 gains the subsection "Empty generated scenarios
  now fail", stating that a generated `#[scenario]` whose feature declaration
  contains no steps now publishes an `EmptyPlan` failure and fails its test
  where `v0.7.0` passed it, with the action to add at least one step or remove
  the scenario; the "Who should read this" list, "Impact at a glance" table and
  "Migration checklist" each gain a matching entry. The change is documentation
  only; `docs/users-guide.md` already carried the behaviour.

- 2027-01-02: the CodeRabbit reconciliation reply on `991cf0d84` (comment
  8296840236) found two defects in that entry, both confirmed against
  `iter_parsed_steps_with_background` in
  `crates/rstest-bdd-macros/src/parsing/feature/mod.rs`, which chains feature
  and rule background steps ahead of the scenario's own: the entry said a
  scenario declaration with no steps fails, but the generated plan includes
  applicable `Background` steps, so only a plan with no steps at all is empty;
  and "What does not need to change" claimed `.feature` files need no changes
  except the source-size limit, contradicting the new action. The entry now
  describes an empty generated plan, notes that a `Background` scenario is
  unaffected, uses the imperative heading "Fail empty generated plans", and the
  audience list, impact table, section 8, "What does not need to change" and
  migration checklist agree. The users' guide wording is aligned with the same
  plan definition (no steps including none from an applicable `Background`),
  and the crate changelog sentence remains accurate.

- 2027-01-02: the follow-up reply on `8b0b7f80f` (comment 8296991375) narrowed
  two points in that wording: an affected scenario is defined by its generated
  plan containing no steps, not by executing no steps (a rejected `skip_unless`
  precondition executes no steps yet still yields a precondition skip, not an
  `EmptyPlan` failure, because the plan is non-empty); and a `Background`
  counts only when it actually supplies steps, since an empty `Background` adds
  none. The migration guide's audience list, impact table, section 8, "What
  does not need to change" and checklist, and the users' guide sentence, now
  say the plan consists of the steps in any applicable feature `Background`,
  then the owning rule's `Background`, then the scenario's own steps.

- 2027-01-02: the follow-up reply on `c42f1d6b3` (comment 8297128472) accepted
  both earlier points and found one remaining defect: the wording gave the plan
  order in reverse. `iter_parsed_steps_with_background` chains
  `entry.background_steps()` (feature `Background` then owning rule
  `Background`, per `scenario_view.rs`) ahead of the scenario's own steps, so
  the migration guide's audience list, section 8, "What does not need to
  change" and checklist, the users' guide sentence, and this log now state the
  order as feature `Background`, rule `Background`, then scenario steps.

- 2027-01-02: addressed the refreshed `Observability` pre-merge warning that
  the new precondition terminal warning (`drive::precondition_skip`) carried no
  scenario identity. A precondition rejection never enters a driver, so no
  `scenario` span is current when the warning is emitted; the warning now
  carries the plan's `name`, `source` and `line` next to `has_message`, and
  still never logs the rejection text.
  `tests/runner_instrumentation/precondition_warning.rs` (registered from
  `runner_instrumentation.rs`) captures the warning through the existing
  subscriber and asserts the three identity fields, both message states, and
  the absence of the rejection literal. The developers' guide records the
  outside-the-span reason.

- 2027-01-02: addressed the refreshed `Testing (Overall)` pre-merge error that
  no generated-path test drained the published record for a returned step
  failure and that `macro_plan` / `MacroStepBridge` had no direct unit tests.
  `tests/generated_failure_publication.rs` (with the embedded
  `tests/features/generated_failure_publication.feature`, parsed by the macro
  and read with `include_str!` so no test reads the filesystem) drives real
  `#[scenario]` tests whose steps panic, return a fallible `Err`, or skip; each
  drains the records and asserts one publication, the `FailureKind` (`Panic`,
  `Assertion`), the scenario path and line, and the terminal line taken from
  the step row (`terminal_column` absent), and the skip case also checks the
  bypassed trailing step in the registry dump. The direct unit tests in
  `src/context/tests/outcome_publisher.rs` cover `macro_plan` (five-tuple
  source lines, `scenario_line == 0`, tags, scope, skip permission, absent
  column) and `MacroStepBridge` (`record_step` terminal source, bypassing later
  steps without running insertion, `mark_skipped`, and out-of-range index
  ignored). All 6 unit and 3 integration tests pass with default and
  `--no-default-features` features.

- 2027-01-02: the diff-scoped `cargo-mutants` list on the PR diff against
  `c3295a4c2` is 335 mutants in 35 changed production files once the scheduled
  workflow's `exclude-globs` are applied (largest files: `reporting/status.rs`
  41, `reporting/conversion/kani/expected.rs` 38, `runner/plan_labels.rs` 24,
  `context/outcome_publisher.rs` 23, `reporting/junit.rs` 20,
  `reporting/conversion/validate.rs` 18, `reporting/conversion/decision.rs`
  14). The in-place `crates/rstest-bdd/src/reporting/conversion/decision.rs`
  slice (14 mutants, `--baseline skip --timeout 300`,
  `cargo test -p rstest-bdd --lib --all-features` with `reporting::conversion`)
  is recorded below with its outcome and survivor disposition. The 2027-01-02
  scheduled mutation run (#1177) failed its unmutated baseline because
  `crates/rstest-bdd-harness/tests/variant_admission.rs` requires a prepared
  variant-admission record and `make prefetch-fixture-deps` does not create it,
  so a `workflow_dispatch` run on this branch would fail the same baseline
  before testing any mutant; the remaining sweep is delegated to the scheduled
  workflow post-merge as recorded in Outstanding claims.

- 2027-01-02: addressed the `1143-EP-20270102-2` (PR #1166) and
  `1143-ISSUE-20270102-3` findings and the refreshed `Unit Architecture`
  pre-merge error.
  - **Run-start skip policy.** `SkipPolicy::for_plan` no longer calls
    `config::fail_on_skipped()`. `runner::scope::resolve_fail_on_skipped` is
    the one reader (used by `ScenarioScope::new` and by the generated code's
    `__macro_support::scenario_fail_on_skipped`), the guard stores the value
    resolved when the scenario body starts and passes it to
    `MacroStepBridge::new(plan, fail_on_skipped)`, and
    `bridge_keeps_the_policy_resolved_before_a_global_change` flips the global
    between construction and `into_outcome` to show the outcome keeps the
    run-start policy. `tests/skip_parity` covers the driver path; the new unit
    test covers the bridge.
  - **Module split.** `context/outcome_publisher.rs` is now the publication
    seam only (`publish_outcome`, `publish_completion`, `publish_skip`,
    `finish_precondition`). `context/step_bridge.rs` owns `MacroStepBridge`
    and `macro_plan`, and `context/outcome_presentation.rs` owns the panic
    wording (`panic_conversion_failure`, `panic_empty_plan`,
    `panic_forced_skip`) shared by the precondition bridge, the completion
    boundary and the generated skip handler (`publish_skip`). The generated
    skip handler no longer duplicates the `fail_on_skipped` panic text in
    `quote!`; it calls `publish_skip`. The four macro assembly snapshots are
    regenerated.
  - **Kani mutation evidence re-run on the current harness.** With
    `FailureShape::EmptyPlan` mutated to `Decision::Passed`,
    `make kani` fails `conversion_decision_is_total` with "a failed input must
    preserve the documented failure kind" (472 checks, 2 of 3 harnesses
    verified); with `decide_passed`'s zero-step guard mutated to
    `Ok(Decision::Passed)`, `make kani` fails `an_empty_pass_is_not_converted`
    with "a zero-step passing outcome must be refused as EmptyPlan" and
    `conversion_decision_is_total` with "an inconsistent input must be refused
    with the documented error". Both mutations were reverted and
    `decision.rs` restored (SHA-256 `8410159c…` matches the pre-mutation
    file). The earlier one-off mutation wording recorded on 2027-01-01 predates
    the harness rewrite and is superseded by these two results.
- 2027-01-02: an in-place `cargo mutants --no-config --in-place` run on
  `reporting/conversion/decision.rs` with `--baseline skip --timeout 300` and
  the conversion unit tests
  (`cargo test -p rstest-bdd --lib --all-features -- reporting::conversion`,
  passed as `-- --lib --quiet`) on the restored tree: 14 mutants tested in 73
  m, 8 caught, 6 unviable, 0 missed, 0 timeout. The 6 unviable mutants are
  cargo-mutants' function-level `replace … with Ok(Default::default())`
  replacements; `Decision` implements no `Default`, so the mutant does not
  compile and is reported unviable rather than missed. Every viable mutant
  (condition and negation changes in `decide_passed`, `decide_skipped`,
  `decide_step_failure` and `decide_forced_skip_failure`, plus `==` and `>=`
  flips) was caught by the conversion unit tests. No survivor in this slice.

- 2027-01-02: addressed the refreshed `Unit Architecture` pre-merge error on
  `1eda14f74` (the precondition command path read ambient `fail_on_skipped`
  through `ScenarioScope::new`, and combined diagnostics, conversion,
  publication and panic wording in one command).
  - **Explicit run-start policy on the precondition path.**
    `runner::engine::precondition_skip_outcome(plan, fail_on_skipped, message)`
    (re-exported `pub(crate)` from `runner`) builds the policy from the
    supplied value; `finish_precondition` takes `fail_on_skipped` as an
    explicit second argument and no longer constructs a `ScenarioScope`. The
    generated `skip_unless` prelude resolves the value once with
    `scenario_fail_on_skipped()` and passes it, matching the generated
    scenario guard's `MacroStepBridge::new(plan, fail_on_skipped)`.
  - **Separated workflow units.** `finish_precondition` now only assembles and
    hands the outcome to `publish_skip`, which converts and publishes once and
    folds through `reject_forced_skip`; the generated prelude records the
    bypassed-step diagnostics itself through the new hidden
    `__macro_support::record_precondition_bypassed`, so the publication command
    reads no diagnostics-registry state and the panic wording stays in
    `outcome_presentation.rs`. The assembly snapshot is regenerated.
  - **Tests.** `tests/precondition_bridge.rs` (3 passed) passes the explicit
    policy and no longer mutates the global; the new
    `src/context/tests/precondition_policy.rs` (2 passed) holds the process
    global at the opposite value to prove the argument is the only policy
    source. The lib binary deliberately registers a duplicate step in
    `registry::introspection`'s tests, which makes `STEP_MAP` panic on first
    resolution, so the policy tests depend only on the publication seam, and
    bypassed-step recording stays on the generated integration path.
    `context::tests::outcome_publisher` (7 passed) and
    `skip_without_unwinding` (16 passed) also pass.
  - **Publication boundary.** Documented in `outcome_publisher.rs` and
    `docs/developers-guide.md`: the process-global `reporting::record`
    collector is the deliberate publication boundary because a generated test
    expansion has no per-run sink; the JSON and JUnit reporters and the
    diagnostics registry dump read a non-clearing `reporting::snapshot`, and
    tests isolate by draining with `reporting::drain` under a serial guard.
    The wording was corrected after the review reply on `398450ba3` pointed out
    that only the test isolation path drains the collector.
  - **Decision D8 updated for the revised boundary.** The
    `1143-EP-20270102-4` assessment noted that D8 still said
    `finish_precondition` records bypassed diagnostics. D8 now states that the
    generated prelude records them through
    `__macro_support::record_precondition_bypassed` before publication and that
    `finish_precondition` reads no registry state; a direct caller that wants
    the bypassed steps dumped must record them itself. `JUnit` in the
    publication-boundary module docs is backticked for
    `clippy::doc_markdown` (`436c0e4cf`).
  - **Advisory cleanups from the `436c0e4cf` pre-merge summary.** CodeRabbit's
    pre-merge summary (10 passed, 0 failed) left three non-blocking notes,
    all cleared here: the uncalled `failure_context_line` helper introduced by
    this branch is deleted from `context/__macro_support.rs`;
    `docs/repository-layout.md` now lists `verus/reporting/` alongside the
    other proof trees; and roadmap 13.2.1 carries a progress note recording
    that the reporting prerequisite (issue #1143) is delivered while replacing
    the generated step loop with the runtime runner remains open for #1144.

- 2027-01-02: cleared the one failing row of the `d408f179b` pre-merge summary
  (`Testing (Compile-Time / Ui)`) and its advisory notes.
  - **Compile-time trybuild coverage.** `reporting_status_compile.rs` is a
    compile-pass fixture matching `ScenarioStatus` with the wildcard a
    downstream crate needs, reading every `SkippedScenario` and
    `FailedScenario` accessor, binding `ScenarioRecord::line()` to
    `Option<u32>`, and matching every `FailureKind` variant. Two compile-fail
    fixtures pin the breaking changes: `scenario_status_exhaustive.rs` (E0004,
    an exhaustive downstream match rejected because the enum is
    `#[non_exhaustive]`) and `scenario_record_line_not_u32.rs` (E0308,
    `record.line()` used as `u32`). The `.stderr` snapshots were generated with
    trybuild 1.0.122 in a stand-in crate whose `src/reporting/status.rs` is
    copied verbatim from this worktree, using normal compiler output rather
    than `TRYBUILD=overwrite`, and their wording matches a direct probe under
    the pinned `nightly-2026-12-03` toolchain. The pass fixture is registered
    in `run_passing_ui_tests` and both fail fixtures at the head of
    `run_failing_ui_tests` in `tests/trybuild_macros/catalogues.rs`.
  - **Advisory documentation gaps closed.** `docs/users-guide.md` now names the
    `failed` JSON status label and describes the `skip` and `failure` objects,
    and its JUnit paragraph covers the `<failure>` element for failed scenarios
    and fails-on-skip skips plus the suite counts. `docs/developers-guide.md`
    names `runner::scope::resolve_fail_on_skipped` and the `pub(crate)`
    `runner::SkipPolicy` in the publication-seam passage.

- 2027-01-02: rebased onto `70d46eeae` (main's GPUI 0.3.0 release change
  claimed ADR-0044 for the vendored shim decision), replaying 71 commits from
  the exclusive base `2165c66b0` with the Weave merge driver bypassed through a
  command-scoped `git merge-file --zdiff3` override, as the managed user-wide
  enrolment is not repository consent for an unattended replay.
  `docs/contents.md` conflicted twice (`06c5ea04b` adds the branch's ADR entry
  next to main's new entry; `1257c7120` renumbers it); both resolutions kept
  main's ADR-0044 GPUI entry and `[adr-0044]` link and renumbered this branch's
  ADR to ADR-0045. The follow-up commit renames the ADR file to
  `adr-0045-runner-to-report-conversion.md`, retitles it, and updates the
  CHANGELOG, design, roadmap and ExecPlan references.

## Decision log

- D1–D6 above were fixed before implementation; see the issue body for the
  originating requirements.
- 2027-01-01: **count table reconciled after the `1143-EP-20270101-1` and
  `1143-PROOF-20270101-1` assessments.** D1 and every doc now state pass
  `(1,0,0)`, ordinary skip `(1,1,0)`, forced skip `(1,1,1)` (including a
  precondition skip forced by policy), and failure or empty plan `(1,0,1)`,
  matching `reporting::junit::counts`, the Verus `counts_of` model and
  `junit_counts_are_total`. A forced precondition skip stays a forced `Skipped`
  record, not `Failed`.
- 2027-01-01: **empty-plan precedence in `assemble`.** The empty-plan check now
  runs before any terminal is interpreted, so an empty plan rejected by its
  precondition assembles as an `EmptyPlan` failure rather than a permitted
  skip, matching the fold and the report. Covered by the assemble unit test, a
  conversion unit test, a source-neutral integration test and the property
  oracle.
- 2027-01-01: **per-step identity validation.** `record_from` now checks every
  recorded step's index, keyword, text and source against the planned
  invocation for all statuses, not only the failing step's text. Added property
  cases for skipped-step text, keyword and source mismatches.
- 2027-01-01: **awaited-scenario completion before publication.** A non-harness
  awaited scenario now uses `PassRecording::OnCompletion`; its generated body
  passes the user block straight into
  `__rstest_bdd_scenario_guard.complete(..)` so cancellation at a suspension
  point in a step or in the user body publishes nothing. A new test-only
  attribute macro `rstest_bdd_test_macros::cancel_after_first_poll` polls such
  a scenario once and cancels it; `tests/async_scenario_cancellation.rs` covers
  both cancellation points plus an uncancelled control.
- 2027-01-01: **skip permission in the bound-plan identity.** The executed
  plan's `allow_skipped` is part of `ScenarioIdentity` (`BoundPlan` in
  `runner/source.rs`) and is compared by `labels_mismatch` before the label
  snapshot, so a same-location plan with the other permission cannot relabel a
  permitted skip when `fail_on_skipped` is off. The flag is stored beside the
  shared `Arc<PlanLabels>` rather than inside it, because an extra field inside
  the `Arc` payload pushed CBMC's heap model past its bound in the empty-pass
  harness (see Outstanding claims). The property `PlanPermission` pair and the
  unit test `a_plan_with_the_other_skip_permission_is_refused` cover the
  refusal.
- 2027-01-01: **heap-free decision kernel.** `record_from`'s status and policy
  decision moved to `reporting::conversion::decision` (`SkipShape`,
  `FailureShape`, `OutcomeShape`, `Decision`, `decide`), a `Copy` kernel Kani
  explores with the new `conversion_decision_is_total` harness. The empty-pass
  harness leaks its single `ScenarioRecord` result to bound CBMC's unresolved
  drop glue; the residual extraction layer is recorded in Outstanding claims.
- 2027-01-01: **stronger Verus structure and controls.** The proof split into
  `spec.rs`, `totals.rs`, `lemmas.rs` and `witnesses.rs`; `main_n7` now
  compiles the real totals and lemmas against a faulty table so the real
  postcondition fails at `lemmas.rs:38-44`; `witness_three_record_suite` pins
  the exact totals 3/1/2. The proofs workflow path filters now include
  `crates/rstest-bdd/src/reporting/conversion.rs`.

## Outstanding claims

- **Kani heap-layout sensitivity of the empty-pass harness.** `PlanLabels` sits
  behind `Arc` in `ScenarioIdentity`; adding the executed plan's
  `allow_skipped` flag *inside* that `Arc` payload made CBMC unwind `memcmp`
  over a symbolic length past 3,000 iterations in
  `an_empty_pass_is_not_converted` instead of finishing in about 8 s. Keeping
  the flag on `ScenarioIdentity` beside the shared label heap (`BoundPlan`)
  restores the bounded proof. This is a measured property of CBMC 6.8.0's heap
  model, not a correctness claim, and the harness remains mutation-validated
  against the production empty-plan guard.
- **Production conversion extraction layer unproved (follow-up issue).** Kani
  proves the heap-free decision kernel
  `reporting::conversion::decision::decide` over every symbolic policy and
  failure shape (`conversion_decision_is_total`), but `record_from`'s
  extraction of the kernel's `Copy` inputs — identity comparison, the per-step
  `validate_steps` loop, and copying the runner payloads into the record — is
  not covered by an unbounded or exhaustive proof. **Obstacle:** CBMC models
  `Vec`/`String` heaps with symbolic lengths, so a harness that calls
  `record_from` on a symbolic `ScenarioPlan` unwinds `slice::to_vec` and
  `drop_in_place::<[String]>` past 300 iterations, holding gigabytes, and never
  reaches the property; even the concrete empty-pass harness had to leak its
  single `ScenarioRecord` result so CBMC would not model the unresolved `Ok`
  variant's tag drop glue. **Compensating evidence:** the `proptest`
  decision-table oracle drives `record_from` over generated plans, traces,
  policies, inconsistent step identities and missing coordinates and checks
  records, JSON and parsed JUnit against an independent oracle; the unit tests
  pin every `ConversionError` variant; the Kani kernel harness covers the
  decision itself. **Follow-up:** #1180 tracks the residual extraction gap
  under roadmap 13.2.1 (for example, a bounded abstraction over the step count
  and payloads, or a Verus model of the validation loop).
- **Verus model integers and bounds.** The Verus totals are mathematical `nat`
  values; the Rust writer accumulates `usize` over realizable slice lengths.
  Each record contributes at most one to each total, so a total bounded by the
  slice length cannot overflow `usize`. The property test exercises the actual
  writer for generated suites of 0 to 5 records, not every finite suite.
- **Verus controls and correspondence.** `main_n6` probes vacuity after
  applying the real `total_tests_equals_length`, and `main_n7` compiles the real
  `totals.rs` and `lemmas.rs` against a faulty `counts_of` table so the real
  `forced_skip_counts_in_all_three` postcondition fails at its own line. The
  correspondence between the modelled table and production `junit::counts`
  rests on the case-table test in `reporting_reporter.rs` and the Kani count
  harness rather than a proof of the Rust writer.
- **`cargo-mutants` sweep incomplete, with an explicit alternative.**
  **Obstacle:** the diff-scoped sweep (`cargo mutants --list -D`, 335 mutants
  over 35 changed production files after the scheduled workflow's exclusions)
  costs about seven minutes per mutant on this host behind the shared compile
  queue; the isolated `git`-free copy-mode build of a single
  `conversion/decision.rs` mutant took over 13 minutes before its first
  outcome, so the full set would need roughly 40 host-hours. **Completed
  evidence:** `reporting/junit.rs` caught 4 of 4 `counts` mutants; the in-place
  `conversion/decision.rs` slice caught all 8 viable mutants (6 unviable
  `Decision::default()` compiles, 0 missed, 0 timeout, 73 m; see Progress
  2027-01-02); the three Kani harnesses are checked with one-off mutations
  recorded in Progress. **Alternative:** the remainder of the sweep is
  delegated to the repository's scheduled `Mutation testing` workflow
  (`.github/workflows/mutation-testing.yml`), which mutates files changed in
  its detection window and accepts a branch or commit through
  `workflow_dispatch` across shards; after merge the daily run covers this
  diff, and a dispatched run on the merged commit can be requested for the same
  scope. The scheduled workflow detects changes within a 25-hour window, so a
  later successful run does not by itself guarantee coverage of this diff;
  after #1177 is fixed, the follow-up run's mutant list must be compared with
  the 335-mutant scope above and its survivor dispositions recorded. The
  completed slices, their survivor dispositions, and the scheduled/dispatched
  runs are linked from the evidence comment on #1134; any survivor found there
  is dispositioned in a follow-up rather than waived. The dispatch itself is
  not performed from this PR because the scheduled lane already fails its
  unmutated baseline on `variant_admission`'s missing preparation record (see
  #1177), and a failing baseline does not test mutants.
