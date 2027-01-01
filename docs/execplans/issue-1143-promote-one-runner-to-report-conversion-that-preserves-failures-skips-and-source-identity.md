# Promote one runner-to-report conversion that preserves failures, skips and source identity (issue #1143)

This ExecPlan (execution plan) is a living document. The sections `Status`,
`Purpose`, `Definitions`, `Decisions`, `Plan of work`,
`Interfaces and dependencies`, `Verification plan`, `Progress`, `Decision log`,
and `Outstanding claims` must be kept up to date as work proceeds.

Status: IN PROGRESS. Branch
`issue-1143-promote-one-runner-to-report-conversion-that-preserves-failures-skips-and-source-identity`,
rebased onto `b70efb1a5` (main owns ADRs 0042 and 0043, so this change's ADR
is ADR-0044). Approved by the user implicitly through the issue prompt; the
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
  `assertion`, `panic`, `other`) plus optional `terminal_path`, `terminal_line`,
  `terminal_column`; `skip` gains optional `terminal_path` and
  `terminal_column` alongside `terminal_line`. The registry dump gains optional
  `failure_kind`, `terminal_path`, `terminal_line`, `terminal_column` and
  `line` becomes nullable. JUnit emits one `<failure type="kind">` element for
  a returned failure, keeps `<skipped>` plus the fail-on-skipped
  `<failure type="fail_on_skipped">` double element and the
  `(tests, skipped, failures)` counts table: pass `(1,0,0)`, ordinary skip
  `(1,1,0)`, forced skip `(1,1,1)`, step failure / empty plan / forced
  precondition skip `(1,0,1)`.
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
  plan as `ScenarioStatus::Failed` with `FailureSite::EmptyPlan`; the fold
  retains its defensive empty check; conversion accepts a structurally valid
  empty-plan failure and refuses a hand-built `Passed` outcome with no steps.
- **D5 — Generated-test publication timing.** Returned step failures, empty
  plans, forced skips and permitted skips are converted and published once
  before the existing test panic or return. A pass is recorded only at the
  successful completion boundary: the guard commits on drop only when the body
  completed and `std::thread::panicking()` is false, so an escaping unwind,
  `#[should_panic]` user panic or abandoned harness future never records a
  pass. An explicit failure record is kept when a test panics (for example a
  `#[should_panic(expected = ...)]` failure scenario), and the guard's
  `recorded` flag prevents a second record.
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
- **D8 — Precondition bypass diagnostics live at the bridge.** The generated
  skip handler recorded bypassed steps for both step skips and precondition
  skips before the conversion moved publication into the runtime. The
  precondition path now records them in the runtime's
  `context::precondition_bypassed` helper, called by `finish_precondition`, so
  the generated code no longer duplicates the diagnostics shape and a
  hand-built plan passed to the bridge is covered.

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
- [ ] Expanded-snapshot and trybuild fixtures updated where expansion changed
      (the four scenario assembly snapshots were updated for the five-tuple
      step rows; the trybuild fixtures must still be re-run against the
      changed `__macro_support::macro_plan` signature).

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
- [x] Kani harnesses over the finite count kernel (`junit_counts_are_total`,
      `an_empty_pass_is_not_converted`) and Verus `verus/reporting/main.rs`
      sequence totals (14 verified, 0 errors). The assembled-outcome policy
      matrix is measured intractable under CBMC's heap model; its obstacle and
      compensating evidence are recorded below and in the developers' guide.
- [ ] `cargo-mutants` over the changed runner/conversion/reporting files with
      survivor dispositions. The one completed run on `reporting/junit.rs`
      caught 4 of its 4 `counts` mutants (`(0,0,0)`, `(0,0,1)`, `(0,1,0)`,
      `(0,1,1)`); the run was interrupted by its wall-time cap while compiling
      its fifth mutant because other jobs held the shared compile queue. The
      per-mutant costs (about 7 minutes each) put a full run over the
      conversion, status and runner files out of reach on this host; the
      one-off mutation checks of the two Kani harnesses are recorded below.
- [x] Docs: design §2.6.5 reporting, ADR-0044 (renumbered from ADR-0042 after
      the rebase; the documentation-examples ADR on main keeps 0042),
      developers' guide, users' guide, v0.8.0 migration guide, crate
      changelog, `make update-public-api` recording.
- [ ] Post evidence to #1134; `make check-fmt`, `make lint`, `make test`,
      `make markdownlint`, `make nixie`.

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
  `ConversionError::EmptyPlan`. The wider `report_policy_matrix` over assembled
  outcomes with symbolic policies was measured intractable under CBMC's heap
  model (see Outstanding claims) and retired.
- Verus: a pure kernel mirroring the status/count mapping proves that the
  totals over any finite sequence of records equal the sum of per-record
  contributions, tied to the Rust mapping by a case table checked by a Rust
  test over the same terminal classes.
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
  conversion ADR is ADR-0044 and is referenced as such from the design,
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
  renumbered to ADR-0044 across the design, changelog, contents and ExecPlan).
  The `docs/contents.md` conflict kept both ADR entries under distinct keys
  (`adr-0043` for main's, `adr-0044` for this branch).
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

## Decision log

- D1–D6 above were fixed before implementation; see the issue body for the
  originating requirements.

## Outstanding claims

- **Kani policy matrix over assembled outcomes (measured intractable).** The
  harness that calls `record_from`/`assemble` on a symbolic-policy plan could
  not be verified: CBMC's heap model unwinds `String`/`Vec<Cow>` drop and clone
  loops without a bound. Obstacle, compensating evidence (proptest oracle, unit
  tests, Verus sequence totals), and the tractable Kani kernels that remain are
  documented in the developers' guide's harness inventory.
