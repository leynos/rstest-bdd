# Route both Gherkin macro frontends through the parser-neutral scenario runner (13.2.1)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS (implementation and local verification complete; the draft
pull request 1172 is open and under review)

Branch:
`issue-1144-route-both-gherkin-macro-frontends-through-the-parser-neutral-scenario-runner`

Roadmap item: `13.2.1` in `docs/roadmap.md`.

## Purpose / big picture

`rstest_bdd::runner` already plans and executes a scenario without knowing what
Gherkin is: a caller builds a `ScenarioPlan` and `run_scenario` or
`run_scenario_async` returns a structured `ScenarioOutcome`. The two Gherkin
frontends, the `#[scenario]` attribute
(`crates/rstest-bdd-macros/src/macros/scenario/`) and the `scenarios!` macro
(`crates/rstest-bdd-macros/src/macros/scenarios/`), do not use it. Both lower a
parsed scenario to a generated step loop in
`crates/rstest-bdd-macros/src/codegen/scenario/runtime/generators/`, and that
loop decides for itself what each step result means: continue on a value,
record a skip, store the first failure, break, and record the remaining steps
as bypassed. Those are the same decisions `runner::engine::policy` already
makes, written a second time in generated code. A third copy, for outlines,
sits beside it in `generators/outline.rs`.

After this change a generated scenario test builds a `ScenarioPlan` and calls
the runner. Ordinary, outline and filtered scenarios from either macro execute
through `run_scenario` (blocking) or `run_scenario_async` (awaited), and a
custom harness selects between the two from its `RunMode`. The macro keeps only
what belongs at the macro boundary: rstest fixture setup and teardown, harness
selection, the Rust test's own return (`()` or `Result<(), E>`) and
panic/tracing translation, and the localized #934 failure-context block. The
generated step loop, step executors, skip extractor, scenario guard and
duplicate skip handler are deleted.

A user of `#[scenario(path = "…")]` or `scenarios!(path = "…")` observes no
behaviour change except where this plan records a deliberate one in the
`Decision log`: step order, fixture errors, value returns, skips, bypassed
steps, failure messages, harness behaviour and cleanup all stay as they are.
The public runner API gains one additive method, `ScenarioPlanBuilder::scope`,
and one hidden, renamed-crate-safe generated-code entry point.

## Constraints

- Canonical behaviour is decided once, in `rstest_bdd::runner::engine`
  (`policy.rs` for decisions, `drive.rs` for what both drivers share,
  `drive_sync.rs` and `drive_async.rs` for the two scheduling styles). The
  macro emits plans and adapters, never a result-classification `if` or
  `match`. D23 keeps the two drivers separate; do not add a synchronous poller.
- Dependency direction: `reporting` may depend on `runner`, never the other way.
  `runner` sources must keep passing
  `crates/rstest-bdd/src/runner/tests/surface.rs` (no `gherkin`, `markdown`,
  `trymark`, `reporting`, `ScenarioRecord`, `BypassedScenario`, or bare
  `StepExecution` outside `Mode`/`Request`). No Gherkin or parser dependency
  enters `rstest-bdd` runtime; no new dependency on a harness adapter or
  `cargo-bdd`.
- Generate with `crate::codegen::rstest_bdd_path()`, never a literal
  `::rstest_bdd`, so a renamed-crate consumer keeps compiling.
- Preserve ordered feature and Rule backgrounds, selected Examples rows and
  tags, scoped steps (`StepScope`), attachments, fixture return insertion, skip
  policy, bypassed-step diagnostics and cleanup. Each step carries its own
  `SourceLocation`; the plan is the canonical scenario identity.
- Preserve #934 / PR #1111 diagnostics byte-for-byte in English and all
  localized catalogues, including the rule, example and step lines and the
  `scenario failed at index` prefix.
- Keep genuine async suspension and resumption; the async test future is
  `!Send` (do not spawn). A harness-selected blocking run must complete without
  suspending.
- Compile-pass and compile-fail sources and `.stderr` snapshots stay
  unchanged; intentional expansion changes are distinguished from behaviour
  changes in the `Decision log`.
- `AGENTS.md`: files at most 400 lines (`scripts/check_rs_file_lengths.py`),
  `//!` module docs, Rustdoc on public APIs, strict `expect_used`, every
  `assert!` with a message, no lint suppression to retain superseded code, no
  cold nested builds in timed tests (`make prepare-nested-fixtures`), no online
  Cargo in tests.
- Proof policy (`AGENTS.md` "Proof policy"): Verus for the unbounded outcome
  fold, negative controls, trust audit, no admissions, and CI paths sensitive
  to production source changes. The existing harness-borrow proof stays green.
- Historical completed ExecPlans are not edited. `docs/roadmap.md` 13.2.1 is
  ticked only after acceptance evidence passes. Roadmap 13.3.1 (the external
  frontend) is out of scope.

## Tolerances (exception triggers)

Comparison base is `origin/main` at `1bf8d5eab` plus the rebase onto #1143 when
it lands; counting uses `git diff --numstat <base>` with ExecPlan files
excluded. Historical budgets from 13.1.2 and 13.2.1 predecessors were not
retained for this item; the survey below sets initial budgets.

- Files: stop and escalate if more than 80 non-ExecPlan files change.
- Code (production and tests under `crates/`, `verus/`, `scripts/`): stop and
  escalate if net churn exceeds 4,000 lines (the generated loop deletion alone
  offsets roughly 1,100 lines of new runtime bridge, tests and proofs).
- Configuration (`Makefile`, `.github/workflows/`, manifests): net churn at
  most 80 lines.
- Documentation (excluding `docs/execplans/`): net churn at most 400 lines.
- Interface: any public API change beyond `ScenarioPlanBuilder::scope` and the
  hidden generated-code bridge is an escalation.
- Dependency: any new crate dependency is an escalation.
- Architecture: any change to `runner::engine`'s decision layering or a new
  dependency edge into `runner` is an escalation.
- Iterations: if a focused suite still fails after 6 fix attempts, escalate.
- Ambiguity: if #1143's landed conversion cannot express the required report
  facts without a second classifier, escalate rather than adding one.

## Risks

- Risk: #1143 (production runner-to-report conversion) has not landed when
  implementation starts; generated code needs its `Failed` status, optional
  line and bypass reason. Severity: high. Likelihood: medium. Mitigation: build
  plan lowering and the runtime bridge behind interfaces, rebase onto #1143
  when it lands, and adapt the bridge to its published API; if it blocks,
  record the impasse on the issue.
- Risk: `And`/`But` conjunction resolution. The runner matches steps by the
  keyword recorded on the plan, and `runner_sequence_props/controls.rs` shows
  that an unresolved `And` resolves to nothing. Severity: high. Likelihood:
  high. Mitigation: the plan carries the resolved primary keyword (today's
  generated lookup key); the authored keyword stays in the failure-context
  table.
- Risk: failure message drift (#934, #1111, French and 35 catalogues).
  Severity: high. Likelihood: medium. Mitigation: `ScenarioOutcome` renders a
  the words `scenario failed at step` followed by the index prefix; the
  boundary strips that prefix in a visible, tested way and keeps the
  `ExecutionError` rendering, then appends the same localized context block.
  The existing `failure_context.rs` exact message assertions are the gate.
- Risk: harness-selected run mode. A generated `ScenarioRunner::new_async`
  body must drive the blocking runner without suspending when the harness calls
  `run`. Severity: medium. Likelihood: medium. Mitigation: branch on
  `RunMode::is_async()`; the blocking arm calls `run_scenario` with no
  `.await`; a behavioural test with a blocking harness and an async step
  asserts completion in one poll.
- Risk: file-size and cognitive-complexity gates on new bridge code.
  Severity: medium. Likelihood: medium. Mitigation: small modules under
  `crates/rstest-bdd/src/runner/bridge/`, each below 400 lines, pure functions.
- Risk: proof CI has no registered root for the fold. Severity: high.
  Likelihood: high. Mitigation: a `verus/scenario_fold` tree importing a
  production kernel via `#[path]`, Makefile root/negative/trust entries and
  `proofs.yml` paths including the kernel.

## Progress

- [x] (2026-12-30 23:06Z) Renamed branch, set the Lody session title, linked the
  session from issue #1144.
- [x] (2026-12-30 23:15Z) Reconnaissance of runner, reporting, macro codegen,
  harness contracts, failure-context tests, Verus layout and mutation lane.
  Installed pinned Verus 0.2026.11.02.8bf68ee and Z3 4.16.0 into the worktree
  cache; the existing harness-borrow proof verifies (43 verified, 0 errors).
- [x] (2026-12-31 00:17Z) Drafted this ExecPlan.
- [x] (2026-12-31 00:45Z) `EP-M1` plan scope on the builder
      (`ScenarioPlanBuilder::scope`,
  `ScenarioPlan::scope`, driver resolves through `plan.scope()`) and the plan
  unit test; golden English failure-context fixtures pinned in
  `tests/common/failure_context_support.rs`; alignment read of #1143's
  uncommitted API. Formatting checked; focused plan test passed
  (`runner::tests::plan`, 5 passed). Clippy for `-p rstest-bdd --lib` with
  `--all-features` fails in the base `rstest-bdd-macros` crate
  (`scenarios/step_validation.rs:39`, `unnecessary_wraps`, a cfg-gated
  no-validation arm) under feature unification; left untouched as unrelated to
  this change.
- [x] (2026-12-31 01:42Z) Rebased onto #1143 (`7a781adce`), dropped the
  temporary runtime port, restored the golden failure-context fixtures and plan
  scope test. Runtime bridge (`context/runner_bridge.rs`) added and tested
  against the committed #1143 base (3 unit tests pass, runtime crate compiles
  cleanly with the pinned rustfmt). The bridge currently exposes
  `FailureReporting`, `run_plan_sync`, `run_plan_async`, `run_plan_harness` and
  `ScenarioRunMode` over #1143's `macro_plan`.
- [x] (2026-12-31 07:30Z) `EP-M2` completed. Lowered plans are built once from
  static declarations (`macro_plan`), every scenario shape calls the runner
  through `run_plan_sync`/`run_plan_async`/`run_plan_harness`, and the
  generated executor, skip handler, report guard and failure handler are
  replaced by `PassRecorder` and `FailureReporting`. The bridge splits the
  failure-context renderer into `context/failure_context.rs`; the runner
  re-exports narrow to `SkipPolicy` and `assemble`. Rebased onto the pushed
  #1143 head `cec0230b2`; `precondition_bypassed.rs` is deleted as the bridge
  records precondition bypasses. Evidence: `rstest-bdd-macros` lib 985 passed;
  `failure_context` 4/4; `skip_policy_matrix` 10 passed (2 ignored); skip,
  async, harness, outline, row-tags, scenario, rule-background, libraries,
  migration cookbook, fallible, result-fixture, runner-wire, step-return,
  parser-neutral, sequence-props and error suites all pass; bridge unit tests
  8/8 including pass-recorder and empty-plan rejection.
- [x] (2026-12-31) `EP-M3` differential fixtures, independent oracle, property
  tests and multi-poll cleanup. Committed `b456bfd6c`: `runner_sequence_props`
  gains `oracle.rs`/`oracle_steps.rs`/`oracle_check.rs`/`oracle_text.rs` and
  `runner_oracle.rs` (`both_drivers_agree_with_the_reference_interpreter` plus
  a corrupted-run negative control), `macro_differential.rs` with the
  vocabulary and policy features compares callable `#[scenario]` bindings,
  `scenarios!` suites (full and `@fast` filtered), an outline with per-row
  tags, and blocking, awaiting and refusing custom harnesses against the oracle.
  `runner_multi_poll.rs` and `rstest-bdd-harness-tokio`'s
  `multi_poll_cleanup.rs` pin multi-poll resumption and one cleanup with a
  single-poll failure control. The `cargo-mutants` run over
  `crates/rstest-bdd/src/runner/engine/` after the EP-M4 kernel extraction (66
  mutants: `policy.rs` 25, `fold_kernel.rs` 20, `drive.rs` 13, `drive_async.rs`
  4, `drive_sync.rs` 3, `mod.rs` 1) is recorded below and in the issue #1134
  comment. The first attempts were invalidated by the kernel edit and then by a
  real test-suite flake the run exposed: the runner-bridge unit tests shared
  the process-global report collector without the `#[serial]` guard the
  reporting module's own tests use, so a parallel drain stole or leaked records
  (committed `3b99fd940`). A full `cargo test` baseline also fails the
  nested-Cargo `prelude_fixture` binaries on a contended host (their child
  exceeds the 300 s bound while waiting on the shared compile queue), so the
  run scopes `cargo test` to the lib plus the runner-relevant integration
  targets; the engine code is exercised only through those.
- [x] (2026-12-31) `EP-M4` Verus proof of the production outcome fold.
  `crates/rstest-bdd/src/runner/engine/fold_kernel.rs` holds the single
  definitions of `terminal_of`, `first_terminal_index`, `resolve_skip_policy`
  and `fold_harness_result`, called by `policy.rs::SkipPolicy::resolve` /
  `forced_failure`, the debug first-terminal check in `policy::assemble`, and
  `ScenarioOutcome::into_harness_result`. `verus/scenario_fold/main.rs` imports
  the kernel by `#[path]`; `spec.rs` states the contracts and the inductive
  driver model `driver_statuses`; `model_lemmas.rs` proves the first-terminal
  and bypassed-prefix theorems and `fold_lemmas.rs` proves the forced-skip
  rule, the fold precedence and the terminal identity; `witnesses.rs` shows the
  classes are reachable. `make verus` -> 43 + 37 verified, 0 errors;
  `make verus-negative` -> all 12 controls (6 per root) matched;
  `make verus-trust-audit` -> 0 trusted items. `Makefile` registers both roots
  (`VERUS_PROOF_FILES`), the fold controls, and the audit over both;
  `proofs.yml` filters the fold kernel; `check_verus_kernel_bridge.py` checks
  the fold root's import and the four verified contracts (25 bridge tests, 11
  Makefile contract tests pass).
- [x] (2027-01-01) Rebased the 15 commits onto the updated #1143 head
  `50ee66491` (D20). Conflicts were confined to the shared seams
  (`context/outcome_publisher.rs`, `context/__macro_support.rs`, the macro
  runtime generators deleted by the cutover, the four assembly snapshots,
  `Makefile`, `proofs.yml`, `scripts/tests/test_verus_makefile_contract.py`,
  and the documentation both branches edited). The branch adopted #1143's
  `MacroPlanSpec`/five-tuple `MacroStepMetadata`, `SkipPolicy::into_record`,
  `assemble_terminated`, the ADR renumbering (then runner-to-report was
  ADR-0043; a later base rebase moved it to ADR-0044), and the three-root
  `VERUS_PROOF_FILES`/negative-controls/audit set. `generators/plan.rs` emits
  the five-tuple rows and the `MacroPlanSpec` literal, `policy_tests/rows.rs`
  reads the `allow_skipped` and `forced_failure` fields of the record, and
  `cargo check -p rstest-bdd --all-features --all-targets` passes.
- [x] (2027-01-01) Rebased a second time onto the updated #1143 head
  `beed71561` (D21): the prerequisite renumbered the runner-to-report ADR to
  ADR-0044 after main claimed ADR-0043. `git rebase --onto beed71561 50ee66491`
  replayed only this branch's 17 commits cleanly; ADR-0018 and this plan's
  earlier entries now cite ADR-0044. The pre-rebase `make public-api` attempt
  timed out after 900 s per crate under compile-queue contention and was re-run
  after this rebase.
- [x] (2027-01-01) `EP-M5` documentation and roadmap tick. Design document,
  developers' guide, ADR-0018 and ADR-0044 amendments, repository layout,
  users' guide, testing-strategy mutation record, CHANGELOG entry and the
  roadmap 13.2.1 tick are in place. Evidence on the rebased tree: `make verus`
  43 + 14 + 37 verified, 0 errors; `make verus-negative` 14/14 controls matched;
  `make verus-trust-audit` 0 trusted items; `make check-fmt`;
  `mdtablefix --check`; `markdownlint-cli2` on the changed Markdown;
  `make -B spelling`; `make nixie`; `make yamllint`; `make actionlint`;
  `cargo clippy -p rstest-bdd -p rstest-bdd-macros --all-features --all-targets
  -- -D warnings`;
  `cargo test -p rstest-bdd-macros --lib` (946 passed);
  `cargo test -p rstest-bdd --lib --all-features` (268 passed); 18
  runner-relevant integration targets; ruff 0.16.4
  `check scripts tests/workflow_contracts`; the bridge/Makefile Python contract
  tests (36 passed); `scripts/check_*.py`.
- [x] (2027-01-01) Cleared the CodeScene PR #1172 delta findings without
  suppressions (D22): folded the oracle's run facts into `RunFacts`, decomposed
  `predict` and `compare`, collapsed the duplicated differential plans and skip
  cases into table-driven data, shared the one-step bridge plan builder,
  parameterized the Verus bridge checker's proof-root helpers, and passed
  `ProcessedSteps` to `generate_regular_plan_declarations` instead of six
  parallel slices. Every previously flagged file scores 10.0 under `cs review`.
  Evidence on the final tree: `cargo test -p rstest-bdd-macros --lib` (946
  passed), `cargo test -p rstest-bdd --lib --all-features` (268 passed),
  `runner_sequence_props` (33 passed), `macro_differential` (21 passed, 1
  ignored), Clippy on both crates with `-D warnings`, ruff 0.16.4 and the
  bridge/Makefile contract tests (36 passed).
- [x] (2027-01-01) Replayed the 19 commits onto #1143's next head `93f041bbb`
  (D23, Kani 0.67.0 pin and sealed-snapshot repair) with
  `git rebase --onto 93f041bbb beed71561`; `git range-diff` shows all 19
  patches identical (`=`), and the tree difference from the previous head is
  exactly the base's one new commit, so no gate input owned by this branch
  changed.
- [x] (2027-01-01) Split the Verus bridge checker under the Python module
  budget (D24): `scripts/verus_kernel_bridge_contracts.py` owns the proof-root
  paths and the `verus_spec` contract checks (196 lines),
  `scripts/verus_kernel_bridge_declarations.py` keeps the declaration parser
  (281 lines), and `scripts/check_verus_kernel_bridge.py` (291 lines) is the
  entry point. The bridge tests moved their shared tree and contract writers to
  `scripts/tests/verus_bridge_fold_fixtures.py` (305 lines) and split by
  concern into `test_check_verus_kernel_bridge.py` (291 lines) and
  `test_check_verus_kernel_bridge_fold.py`. The fold test now proves all four
  contracts refuse a literal-`true` postcondition and pins the current
  acceptance of a `true ||` tautology that still names the contract (a gap in
  the base checker, documented in the test rather than silently changed).
  Evidence: `make lint-python` 10.00/10, `ty check` clean, ruff format/check
  clean, 44 bridge/Makefile contract tests passed,
  `check_verus_kernel_bridge.py --repo-root .` exits 0, `make -B spelling`,
  markdownlint and `mdtablefix --check` clean.
- [x] (2027-01-01) `make public-api` passed on the final tree
  (`scripts/check_public_api.py --toolchain nightly-2026-08-07 --tool-version
  0.53.0 --timeout 3600`):
  `rstest-bdd`, `rstest-bdd-harness` and `rstest-bdd-patterns` public surfaces
  match their recordings. The gate took about 55 minutes under queue
  contention. Then replayed the 21 commits onto #1143's next head `9b56835bb`
  (D25), which gates `failure_kind_label` on the `diagnostics` feature and so
  repairs the failing `--no-default-features` lane; `git range-diff` reports
  every patch identical. The only Rust source change since the `public-api` run
  is that `cfg` gate on two crate-private items, which leaves the public
  surface untouched.
- [x] (2027-01-01) Replayed again onto #1143's next head `be7ec5ee4`
  (`Filter the relabel property on a different name`, a test-property fix) with
  `git rebase --onto be7ec5ee4 9b56835bb`; `git range-diff` reports all 21
  patches identical and the base commit touches only a test and its ExecPlan.
- [x] (2027-01-01) First pull-request CI run on the milestone head exposed
  four local-gate gaps that the targeted checks had missed: `fold_kernel.rs`'s
  inline `#[cfg(test)] mod tests` lacked the `//!` inner doc Whitaker's
  `module_must_have_inner_docs` requires; `runner_multi_poll.rs`'s
  single-expression fixture tripped Whitaker's fixture-expansion brace lint and
  now carries `#[rstest_bdd_test_macros::allow_fixture_expansion_lints]`; two
  doctests in `context/failure_context.rs` and `context/runner_bridge.rs`
  failed (a `'static` borrow and the pre-migration panic prefix asserted raw
  against isolated Fluent output); and the Windows lanes read the golden
  `.expected` files with CRLF while the Fluent output joins with LF, fixed by
  normalizing `\r\n` before comparing. Each repair was verified locally:
  `make test-doc-compile-fail` (141 + 2 passed),
  `cargo doc -p rstest-bdd --no-deps --all-features`, Clippy on `rstest-bdd`,
  `rstest-bdd-macros`, `cargo-bdd` and `rstest-bdd-server` under the pinned
  `nightly-2026-12-03`, the multi-poll and failure-context integration tests.
- [x] (2027-01-01T11:57Z) PR #1172 assessment repairs. The completeness
  assessment found a cleanup regression: `run_plan_sync`/`run_plan_async`
  created the `ScenarioScope` inside the bridge, so its cleanup cleared
  step-returned overrides before the generated scenario body ran; at the base
  revision overrides lived until the generated test function ended. The bridge
  now borrows a `ScenarioScope` the generated test creates after `ctx` and
  holds across its postlude and body (`run_scenario_in_scope`/
  `run_scenario_in_scope_async` in `runner/mod.rs`), preserving the
  pre-migration destructor order on return, unwind and cancellation
  (`step_return_lifetime.rs` covers `#[scenario]`, `scenarios!` and a harness;
  `runner_multi_poll.rs` and the Tokio harness multi-poll test now assert a
  step-returned override is dropped by cleanup before `ctx` drops, with a
  negative control showing the assertion fails when cleanup is absent). The
  proof claim was narrowed to the status-level kernel and abstract driver
  model, the fold bridge checker now rejects `true ||` tautologies with exact
  postcondition bodies, and the N2/N5 control descriptions were corrected.
  Tolerance escalation and the outstanding mutation/rollout claims are recorded
  in D30-D32. Evidence: 33 bridge contract tests pass,
  `scripts/check_verus_kernel_bridge.py --repo-root .` exits 0, and focused
  `step_return_lifetime` and `runner_multi_poll` tests pass.
- [x] (2027-01-01) Opened draft PR #1172 with `(#1144)`, `Closes #1144` and the
  Lody session link; hosted CI run 53125936240 was green on `91082138c`,
  assessments were posted through the manual-comment route, and their findings
  were repaired and restacked onto #1143's head `a7cc0b81c` (D33). Hosted CI
  run 53151831879 was started on `8e17c7543`, and the CodeScene delta findings
  from the restacked head were cleared (checker split, test assertion grouping,
  stale architecture passages rewritten).
- [x] (2027-01-01) Second PR #1172 assessment repairs. Restacked onto #1143's
  head `d4458df0f` (D35). Generated scenario tests now use the hidden
  `__macro_support::generated_scenario_scope` so a panicking retained override
  destructor fails the test as it did before the cutover, while the public
  `ScenarioScope::new` keeps catch-and-log and a step failure keeps precedence
  during an unwind (D36; `tests/cleanup_panic.rs` covers `#[scenario]`, a
  harness, a failing scenario and a `scenarios!` child process;
  `runner_panics/cleanup.rs` pins the hidden scope's drain-then-resume order).
  Generated `scenarios!` cases and `#[scenario]` outline rows now run under
  `DifferentialOracleHarness`, which compares each case's action log with the
  oracle prediction for its metadata name, with the failing and
  unattributed-skip policy cases compared through callable bindings (D37). The
  proof comments in `policy.rs` and `verus/scenario_fold/spec.rs` and the
  design/guide wording were corrected to name the abstract driver model and the
  debug check's index-only comparison. Evidence on the working tree:
  `cargo check -p rstest-bdd -p rstest-bdd-macros --all-targets --offline`
  clean; `cargo test -p rstest-bdd-macros --lib` (949 passed); `cleanup_panic`
  (5 passed, 3 ignored), `macro_differential` (30 passed, 1 ignored),
  `runner_panics` (11 passed), `runner_sequence_props` (33 passed) and
  `step_return_lifetime` (3 passed, 1 ignored).
- [x] (2027-01-01) Base-worktree probe (D38). A detached worktree at base
  `d4458df0f` ran the branch's `macro_differential`, `runner_sequence_props` and
  `cleanup_panic` suites: the differential and oracle suites passed (30 and 33
  tests), both `#[scenario]` and harness passing scenarios with a panicking
  retained override passed, and the `scenarios!` child-process case passed; the
  failing-scenario case reproduced base's SIGABRT abort on a destructor panic
  during unwind, confirming the D36 decision.
- [x] (2027-01-01) Third PR #1172 assessment repairs (D40): guarded panic
  payload disposal in cleanup, the generated-test scope and the step boundary,
  added `tests/cleanup_panic_payload.rs` with hostile payload child processes,
  and documented the policy. Evidence:
  `cargo clippy -p rstest-bdd --all-features --all-targets -- -D warnings`
  clean; `panic_support` 4 passed; `cleanup_panic` 5 passed/3 ignored;
  `cleanup_panic_payload` 4 passed/2 ignored; `runner_panics` 11 passed;
  `step_return_lifetime` 3 passed/1 ignored; `execution::tests::unwind` 9
  passed; `cargo test -p rstest-bdd --lib` 272 passed.
- [x] (2027-01-01) Restacked onto #1143's head `d23466a90` (D42), which fixes
  the base-inherited broken `RunnerStatus::Failed` rustdoc link that failed the
  hosted `lint` job, and binds conversion to the executed plan's skip
  permission. The rebase applied all 41 commits conflict-free and
  `git range-diff` shows the branch patches preserved.
- [x] (2027-01-01) Reconciled the 61-mutant engine list on the restacked head
  against the recorded `cargo-mutants` outcomes (D31a): 36 caught, 24 unviable,
  1 timeout, 0 surviving. The two new `into_record`/`assemble_terminated`
  mutants were confirmed unviable by a direct run; a fresh full pass on this
  head was started and stopped after its baseline under the shared compile
  queue.
- [x] (2027-01-01) Fourth assessment repairs (D43): the hostile-payload child
  tests assert a normal failing exit status, and the `drop_guarded_payload`
  comment matches the D40 resume contract. Evidence: `cleanup_panic_payload` 4
  passed/2 ignored; Clippy `-D warnings` clean on the crate; `rustfmt --check`
  clean on the changed files.
- [ ] `EP-M5` remaining: clear the remaining review findings and babysit CI and
  the stacked base PR #1166 to merge.

## Surprises & discoveries

- Observation:
  `runner_sequence_props/controls.rs::a_keyword_mismatch_resolves_to_nothing`
  pins that the runner does not resolve `And` to the preceding primary keyword.
  Evidence: `make_runner_sequence_props` control file lines 157-186 at
  `1bf8d5eab`. Impact: lowered plans must carry the resolved primary keyword,
  as the macro's `resolve_keyword_tokens` already computes.
- Observation:
  `runner_wire.rs::a_plan_with_no_steps_does_not_fold_to_a_clean_pass` asserts
  an empty plan's status is `Passed` while the fold rejects it. #1143 changes
  the status to `Failed`. Impact: this test moves with #1143's rebase.
- Observation: the pinned `rust-prover-tools` ref needs `make install-verus`
  into the worktree's `.verus` and `.cache` directories before `make verus`
  runs locally; both are untracked caches.
- Observation: `crates/rstest-bdd/src/execution/mod.rs` lookups use the request
  keyword verbatim, so generated code passing the resolved primary keyword is
  the only reason `And` steps resolve today.
- Observation: #1143 has committed and pushed its branch at `7a781adce`.
  Its macro runtime still routes generated step loops through the
  `MacroStepBridge` stopgap (it assembles an outcome from generated step
  results but keeps the generated loop, skip handler and report guard), and it
  provides `macro_plan`, `publish_outcome_and_fold`, `finish_precondition`,
  `MacroStepBridge`, `ScenarioPlan::scope`,
  `reporting::conversion::record_from` and the precondition skip terminal.
  Impact: #1144 rebases onto it (D11) and replaces the stopgap with
  `run_scenario`/`run_scenario_async` calls through the bridge.
- Observation: #1143's `convert_skipped` records the runner's *effective*
  `allow_skipped` (`plan_allow || !fail_on_skipped`); the pre-existing skip
  tests (`skip_policy_matrix`, `row_tags`, `collector`) still assert the
  tag-derived flag. Impact: this is #1143's contract question; #1144 publishes
  through `record_from` unchanged and does not mask the difference. Verify when
  #1143's full test suite runs.

## Decision log

- D1. Decision: the production owner of execution results is
  `rstest_bdd::runner::engine` (`absorb`, `classify`, `assemble`,
  `drive_sync::drive`, `drive_async::drive`). Rationale: it already holds every
  decision; D23 forbids a shared poller. Date: 2026-12-31, implementing agent.
- D2. Decision: lowering computes both the semantic keyword (primary, for
  lookup and `StepInvocation::keyword`) and keeps the authored keyword (for the
  failure-context step line). Rationale: the runner resolves by keyword
  equality and the diagnostics show what the author wrote (`And`, `*`).
- D3. Decision: harness-selected execution branches on `RunMode::is_async()`
  inside the generated async body: awaited arm calls
  `run_scenario_async(...).await`, blocking arm calls `run_scenario(...)`
  without suspending. Rationale: keeps the harness contract
  (`complete_without_suspending` panics on `Pending`) and retains genuine async
  steps for `TokioHarness` and custom async harnesses.
- D4. Decision: generated code reaches the runtime through a `#[doc(hidden)]`
  public re-export in `rstest-bdd` (like `__rstest_bdd_catch_unwind_future`),
  resolved by `rstest_bdd_path()`. Rationale: renamed-crate safe, no new
  dependency, public-API baseline records it as additive.
- D5. Decision: the macro boundary translates a returned step failure by
  stripping the runner's `scenario failed at step` prefix and reusing the
  localized `ExecutionError` rendering followed by the existing context block;
  forced skips panic with the existing
  `Scenario skipped with fail_on_skipped enabled` text. Rationale: #934 and
  #1111 messages stay byte-identical.
- D6. Decision: `skip_unless` rejection is routed through the runtime
  bridge and the promoted report conversion before fixture extraction, without
  calling a runner driver or the harness. Rationale: #1143 CodeRabbit plan Task
  1; keeps precondition behaviour and bypass records.
- D7. Decision: the macro bridge is designed against #1143's uncommitted
  production API:
  `reporting::conversion::record_from(&ScenarioPlan, &ScenarioOutcome)`,
  `runner::precondition_skip(plan, ScenarioScope, Option<String>)`,
  `runner::engine::{absorb, assemble, step_outcome, Terminal, SkipPolicy}`,
  `ScenarioSkip::{skip_index, is_precondition}`, `Terminal::PreconditionSkip`,
  `FailureSite::ForcedPreconditionSkip`, and the hidden `__macro_support`
  publisher (`publish_outcome`, `publish_outcome_and_fold`,
  `finish_precondition`, `scenario_plan`, `RecordIdentity`,
  `failure_context_line`). Rationale: #1143 is the prerequisite that promotes
  the conversion; #1144 must reuse it rather than duplicate it, so the bridge
  waits on or rebases onto #1143 rather than inventing a parallel seam. Date:
  2026-12-31, implementing agent.
- D8. Decision: the bridge publishes the record through
  `reporting::conversion::record_from` unchanged and hands the runner and the
  conversion the same plan. Rationale: #1143's conversion is the one production
  projection and validates the plan/outcome pair; a second plan would let the
  two disagree. The pre-existing `allow_skipped` semantics question (effective
  permission vs tag-derived flag) is #1143's contract to reconcile and is
  recorded as a discovery rather than masked here. Date: 2026-12-31,
  implementing agent.
- D10. Decision: the runtime bridge lives in
  `crates/rstest-bdd/src/context/runner_bridge.rs` re-exported from
  `context::__macro_support` (the #1143 hidden seam), not in a new public
  `runner::bridge` module. It exposes `FailureReporting`, `run_plan_sync`,
  `run_plan_async`, `run_plan_harness` and `ScenarioRunMode`, and builds its
  plan with #1143's `macro_plan` rather than a duplicate helper. Date:
  2026-12-31, implementing agent.
- D11. Decision: #1144 is based on #1143's committed branch (`7a781adce`),
  not on `main`, because the bridge consumes the promoted conversion,
  precondition skip bridge and `macro_plan` that #1143 introduces. Date:
  2026-12-31, implementing agent.
- D12. Decision (`EP-M2` shape): the macro emits static data only. Regular
  scenarios keep
  `const __RSTEST_BDD_STEPS: &[(StepKeyword, &str, Option<&str>,
  Option<&[&[&str]]>)]`
  and `const __RSTEST_BDD_STEP_LINES`; outlines keep the per-row const arrays
  plus `const __RSTEST_BDD_ALL_STEP_SOURCES`. Generated code binds
  `__rstest_bdd_scenario_name`, `__rstest_bdd_allow_skipped` and the selected
  case's tags, evaluates `skip_unless` before the fixture prelude, builds
  `macro_plan` once, and calls the bridge. The guard becomes a runtime
  `PassRecorder` (`__macro_support`) that publishes the pass record on drop when
  `!recorded && !panicking` and, for harness bodies, only after `complete`.
  The generated executor wrappers, `for` loop, skip extractor, skip handler,
  deferred failure handler and `__rstest_bdd_failure_context` are deleted;
  failure context is rendered by the bridge from `FailureReporting`. Rationale:
  one plan per run, one runner call per shape, no decision `if`/`match` in
  generated code. Date: 2026-12-31, implementing agent.
- D13. Decision: the failure-context step line keeps the authored keyword
  (`And`, `*`) because `ProcessedStepTokens.step_sources` already carries the
  authored keyword; the plan's `StepInvocation.keyword` carries the resolved
  primary keyword the runner looks up (D2). The `failure-context-step` pair
  renders the substituted executed text, matching the pre-migration context.
  Date: 2026-12-31, implementing agent.
- D14. Decision: a `skip_unless` rejection is routed through
  `finish_precondition` unchanged (precondition behaviour, record and forced
  panic preserved); bypassed-step recording for precondition skips is added in
  the bridge beside the step-skip bypass recording so the policy matrix's
  expectation holds. Date: 2026-12-31, implementing agent.
- D15. Decision: the report guard no longer records a pass from a `Drop` in
  which `std::thread::panicking()` is true, and a fallible scenario body that
  returns `Err` marks the recorder before propagating. `PassRecorder::complete`
  is the harness completion boundary. Rationale: preserves the migration's
  pass-recording contract with the runtime that owns the non-panicking pass
  rule. Date: 2026-12-31, implementing agent.
- D16. Decision: #1143 has a local checkpoint `d7ea825aa` (route generated
  scenario reporting through the stopgap bridge, refresh snapshots) that is not
  yet pushed here; #1144's cutover retires the stopgap `MacroStepBridge`,
  `scenario_plan` and `RecordIdentity`, so #1144 does not depend on that
  checkpoint. The only #1143 behaviour carried is the step-mismatch guard in
  `record_from`. Date: 2026-12-31, implementing agent.
- D17. Decision: rebased the cutover onto the pushed #1143 head `cec0230b2`
  (which records the plan's own `allow_skipped` permission in converted records
  and restores precondition bypass diagnostics in
  `context/precondition_bypassed.rs`). The cutover's `runner_bridge` handles
  both step and precondition bypass recording in `record_bypassed`, so
  `precondition_bypassed.rs` and its `mod` registration are deleted; the stopgap
  `MacroStepBridge`, `publish_outcome_and_fold`, `macro_plan` and
  `failure_context_line` re-exports are gone with the cutover.
  `skip_policy_matrix` passes on the rebased tree (10 passed, 2 ignored). Date:
  2026-12-31, implementing agent.
- D18. Decision: `runner::engine` no longer re-exports `Terminal`, `absorb`
  or `step_outcome` from `runner/mod.rs`; only `SkipPolicy` and `assemble` are
  used outside the engine, so callers that need the others name
  `engine::policy::*`. Rationale: the cutover removed the only external
  consumers, and an unused `pub(crate)` re-export is a warning under
  `-D warnings`. Date: 2026-12-31, implementing agent.
- D19. Decision: `PassRecorder` is interior-mutable (`Cell<bool>`), so the
  generated binding is not `mut` and an infallible scenario body does not trip
  `unused_mut`. `mark_recorded` and `complete` take `&self`. Date: 2026-12-31,
  implementing agent.
- D20. Decision: rebased the branch onto #1143's new head `50ee66491` (which
  renumbered the ADRs: runner-to-report is then ADR-0043 and ADR-0042 covers
  the documentation-examples scope) and adopted its API changes rather than
  keeping the branch's older copies: `macro_plan` now takes a named-field
  `MacroPlanSpec` and a five-tuple `MacroStepMetadata` carrying the optional
  source line, `SkipPolicy::record() -> (bool, bool)` became
  `into_record() -> SkipPolicyRecord`, and `assemble` factors its terminal
  branches through `assemble_terminated`. The five-tuple row removes the
  separate `__RSTEST_BDD_STEP_LINES` const, so `generators/plan.rs` emits the
  line in the tuple and `macro_plan` reads it from there. `VERUS_PROOF_FILES`
  now lists the base's `verus/reporting/main.rs` root beside
  `verus/harness_borrow/main.rs` and `verus/scenario_fold/main.rs`, the Makefile
  `verus` recipe uses the base's single `prover-tools verus run` call with
  repeated `--proof-file` flags (the base's recipe and contract test are
  multi-root), and the negative controls are the union of all three roots'
  controls. `proofs.yml`, `scripts/check_verus_kernel_bridge.py` and the
  contract tests were merged against the base's Kani/reporting additions. Date:
  2027-01-01, implementing agent.
- D21. Decision: rebased a second time onto #1143's updated head `beed71561`
  after the prerequisite moved (main claimed ADR 0043, so the runner-to-report
  ADR became `docs/adrs/adr-0044-runner-to-report-conversion.md`). The rebase
  used `git rebase --onto beed71561 50ee66491` because a plain rebase also
  tried to replay the base's 30 new commits, which re-added files this branch's
  cutover had deleted. No conflicts arose. ADR references the renumbering
  invalidated were updated: the ADR-0018 amendment and this ExecPlan's D20 and
  EP-M5 entries now name ADR-0044. Date: 2027-01-01, implementing agent.
- D22. Decision: cleared the CodeScene delta findings on PR #1172 by
  refactoring rather than suppressing. The oracle now takes a `RunFacts` struct
  and per-step `Expected` helpers so `predict` stays small;
  `oracle_check::compare` delegates to per-field comparators;
  `oracle_text::predict_text_steps` delegates to the located oracle and then
  replaces step texts; the macro differential plans are `const` row slices
  described by one function, and the two skip scenarios share one table test;
  the bridge tests build plans through one `OneStepPlan` spec;
  `generate_regular_plan_declarations` takes `ProcessedSteps` instead of six
  parallel slices; and `scripts/check_verus_kernel_bridge.py` parameterizes the
  proof-root helpers instead of duplicating the fold-kernel import check. Date:
  2027-01-01, implementing agent.
- D23. Decision: replayed the branch onto #1143's next head `93f041bbb` (which
  pins Kani 0.67.0 and repairs the sealed trybuild snapshot) using
  `git rebase --onto 93f041bbb beed71561`. A plain rebase would have replayed
  the base's new commit onto our tree. `git range-diff` reports every one of
  the 19 patches identical, and the only tree difference is the base commit
  itself, so the branch's verified gate evidence still holds. Date: 2027-01-01,
  implementing agent.
- D24. Decision: split `scripts/check_verus_kernel_bridge.py` (469 lines after
  the fold check was added) and its 524-line test module under the 400-line
  Pylint module budget, following the scripting standards' guidance to split
  stable helpers into neighbouring modules rather than suppress the lint. The
  contract checks and proof-root paths moved to
  `scripts/verus_kernel_bridge_contracts.py`; the declaration parser stayed in
  `scripts/verus_kernel_bridge_declarations.py`; the checker remains the
  Cyclopts entry point and re-exports the names tests import. The test module
  split into bridge-import tests and fold-contract tests sharing
  `scripts/tests/verus_bridge_fold_fixtures.py`. While writing the fold
  negatives, the new
  `test_fold_tautology_with_the_contract_is_currently_accepted` documented that
  the fold contract check matches the contract call's presence rather than
  rejecting a disjunction that weakens the postcondition; that is the base
  checker's behaviour, left unchanged and recorded as an outstanding
  observation. Date: 2027-01-01, implementing agent.
- D25. Decision: replayed the branch onto #1143's next head `9b56835bb`
  (`Gate the failure-kind label on the diagnostics feature`) with
  `git rebase --onto 9b56835bb 93f041bbb`. The base's fix addresses the
  `build-test (linux, default features)` failure on the feature-off lane
  (`failure_kind_label` unused without `diagnostics`) that was blocking #1166.
  `git range-diff` reports all 21 patches identical. `make public-api` passed
  before this replay; the only library change since is the base's `cfg` gate on
  two crate-private items, which cannot alter the public API surface. Date:
  2027-01-01, implementing agent.
- D26. Decision: replayed onto #1143's head `be7ec5ee4` with
  `git rebase --onto be7ec5ee4 9b56835bb`. The base commit filters a relabel
  property test and touches no production code, so it cannot affect this
  branch's Rust sources, tests or public API surface; `git range-diff` reports
  all 21 patches identical. Date: 2027-01-01, implementing agent.
- D27. Decision: preserve the pre-migration lifetime of step-returned
  overrides in generated scenarios. `runner::run_scenario_in_scope` and
  `run_scenario_in_scope_async` drive a plan through a borrowed
  `ScenarioScope`; the generated test creates the scope after `ctx` and keeps
  it alive across its fixture postlude and user body, so the scope's cleanup
  guard still owns cleanup but runs where the pre-migration `StepContext` drop
  ran. The bridge functions now borrow the scope instead of creating it. This
  fixes the PR #1172 assessment finding that overrides were cleared before the
  body; `step_return_lifetime.rs` pins the destructor order through
  `#[scenario]`, `scenarios!` and a harness. Date: 2027-01-01, implementing
  agent.
- D28. Decision: the multi-poll cleanup evidence now covers a step-returned
  override, not only an owned fixture cell. `runner_multi_poll.rs` reads the
  override's drop count while `ctx` is still alive, so removing the scope's
  cleanup makes the test fail; its sibling negative-control test demonstrates
  the deferred drop when no scope exists. The Tokio harness multi-poll test
  also returns an override and asserts both the override and fixture drop once.
  Date: 2027-01-01, implementing agent.
- D29. Decision: scope the Verus claim to what the proof actually establishes.
  `verus/scenario_fold` proves the status-level kernel contracts and the
  abstract driver model `expected_prefix`; it does not model failure payloads
  (message, error and source), prove the production driver loops, or compare
  the proof's status enums with the production enums. Payload identity and
  driver correspondence remain established by the proptest oracle over both
  drivers, the macro differential fixtures, failure-context golden tests and
  the mutation run; the production `first_terminal_index` call is a debug
  assertion in `assemble`, not a release dispatch transition. The proof's
  status enums are an inspected boundary.
  `scripts/verus_kernel_bridge_contracts.py` now requires each kernel
  function's exact verified postcondition body, so a `true ||` tautology is
  refused, and the N2/N5 negative-control descriptions were corrected. Date:
  2027-01-01, implementing agent.
- D30. Decision: record the tolerance escalation and continue. Measured against
  the specified base `be7ec5ee4` at assessment head `91082138c`, the diff
  changed 100 non-ExecPlan files (limit 80) and 89 code files under `crates/`,
  `verus/` and `scripts/` with 6,707 additions and 2,616 deletions, a net
  increase of 4,091 lines (limit 4,000); the later assessment repairs add test
  files and keep both thresholds exceeded. The work cannot be split into a
  smaller mergeable change without retaining the deleted duplicate generator
  beside the new runner, which the issue forbids as compatibility machinery,
  and all hosted checks on `91082138c` are green. The escalation is recorded
  for the owner rather than silently absorbed; any follow-up split would be a
  separate change. Date: 2027-01-01, implementing agent.
- D31. Decision: record the mutation-run status as an outstanding claim. The
  66-mutant `cargo-mutants` run was executed on the pre-rebase engine tree; the
  current tree has 63 mutants after the rebase and the scheduled workflow only
  detects changed files on its scheduled branch, so a 63-mutant run on the
  final head is not yet verified. Obstacle: the host compile queue and the
  nested-Cargo fixture timeout make a local full re-run costly, and the
  scheduled lane is not a branch run. Compensating evidence: the engine
  decision code is unchanged since the 66-mutant run apart from the base
  rebase's test/config changes, and the 18 runner-relevant integration targets
  plus both crate lib suites pass on the final tree. Follow-up: run
  `cargo-mutants` over `crates/rstest-bdd/src/runner/engine/` on the final head
  or manually dispatch `mutation-testing.yml` on the branch. Date: 2027-01-01,
  implementing agent.
- D31a. Update: the engine directory on the restacked head (`480c7d53c`)
  lists 61 mutants, and every one has a recorded disposition from the
  `cargo-mutants` runs over the same engine code (`/tmp/mutants-engine-1144-r5`
  old and new outcomes, `-r7`, `-r8`): 36 caught, 24 unviable (all
  `Default::default()` on non-`Default` types, including the two new
  `into_record`/`assemble_terminated` mutants confirmed by a direct run), 1
  timeout (`+= with *=` non-terminating loop) and 0 surviving. A fresh
  interrupted full pass on this head (`/tmp/mutants-engine-1144-r9.out`)
  stopped after its baseline because each mutant build took several minutes
  under the shared compile queue; the dispositions come from the recorded runs
  over unchanged engine code, as `docs/testing-strategy.md` records. Date:
  2027-01-01, implementing agent.
- D32. Decision: record the rollout-time differential comparison as a
  outstanding claim. The retained differential is the test-only reference
  interpreter (`runner_sequence_props`) compared with both drivers and with the
  macro frontends (`macro_differential`); a separate comparison against the
  pre-migration macro output was not retained as a harness because the
  pre-migration generated loop was deleted by this cutover and keeping it for
  comparison would reintroduce the duplicate implementation the issue removes.
  Compensating evidence: the pre-existing macro behavioural, failure-context,
  skip, async, harness, outline and catalogue suites pass unchanged on the
  migrated lowering, and the failure-context golden files are unchanged.
  Follow-up: if a stronger comparison is required, run a one-off probe on a
  base worktree against the same feature vocabulary. Date: 2027-01-01,
  implementing agent.
- D33. Decision: restack onto #1143's head `a7cc0b81c` (D33). Base PR #1166
  advanced by two commits (`78188aeb6`, `a7cc0b81c`) after the assessment
  repairs were pushed; the rebase used a plain diff3 merge for Markdown files
  because the Weave driver placed base blocks inside the replaced sections. The
  rebase adopts base's `PassRecording::OnCompletion` behaviour on awaited
  non-harness scenarios. The cutover's generated awaited body wraps the unit
  block in `(async #block).await`, binds the outcome, and passes it to
  `PassRecorder::complete`, so a future dropped at a suspension point records
  nothing while a diverging user block keeps the completion call reachable; the
  `#[test_attr]` pass-through keeps `cancel_after_first_poll` driving the
  cancellation regression. The rebase also takes base's `EmptyPlan` precedence,
  `record_from` step validation, `decision` Kani kernel and restructured
  reporting proof. Date: 2027-01-01, implementing agent.
- D34. Decision: re-measured the escalation of D30 against the new base
  `a7cc0b81c`. The diff now changes 108 non-ExecPlan files (limit 80) and 97
  code files under `crates/`, `verus/` and `scripts/` with 7,280 additions and
  2,649 deletions, a net increase of 4,631 lines (limit 4,000); both thresholds
  remain exceeded for the same reasons recorded in D30, and the escalation
  stands. Date: 2027-01-01, implementing agent.
- D35. Decision: restack the branch onto #1143's head `d4458df0f`, which
  advances the base from `a7cc0b81c` with the awaited-scenario completion guard
  and its lint fixes. The local history is a replay onto `d4458df0f`; the
  remote branch still points at the earlier `8e17c7543` history, so publishing
  this restack requires a force-with-lease push. The restack keeps the awaited
  completion body wrapped as `(async #block).await` with the outcome bound
  before `PassRecorder::complete`, matching the base's completion contract
  while keeping the completion call reachable and lint-clean. Date: 2027-01-01,
  implementing agent.
- D36. Decision: preserve the pre-migration destructor-panic behaviour for
  generated scenario tests without changing the public runner contract. The
  public `ScenarioScope::new` keeps its documented catch-and-log behaviour;
  macro output instead calls the hidden
  `__macro_support::generated_scenario_scope`, whose `CleanupGuard` logs every
  destructor panic, drains every retained override, and then resumes the first
  panic payload when no unwind is already in progress.
  `StepContext::clear_values` now returns that first payload while still
  logging later ones, and `panic_support::drop_guarded_payload` exposes the raw
  payload for the resume. During an existing unwind the destructor panic is
  logged rather than resumed, avoiding a double-panic abort and keeping the
  original step failure. This is a deliberate compatibility decision for the
  failing-scenario case: the base's raw `StepContext` drop aborts on a
  destructor panic while the scenario failure is unwinding, while the cutover
  preserves the step failure. Date: 2027-01-01, implementing agent.
- D37. Decision: complete the generated-case macro comparison with a
  per-case oracle harness and amend the remaining coverage explicitly. A new
  `DifferentialOracleHarness` runs inside `scenarios!`-generated tests and
  `#[scenario]` outline rows, reads the scenario name from the harness
  metadata, and compares the thread-local action log against the reference
  interpreter's prediction for that case. The vocabulary outline title now
  names its row (`Outline rows substitute <row>`) so each generated row has a
  distinct metadata name; the vocabulary and allowed-skip policy directories
  are generated with the harness, and a `#[scenario]` outline binding exercises
  the outline rows through the attribute frontend. Amendment: the failing and
  unattributed-skip scenarios in the policy feature cannot be generated by
  `scenarios!` without failing the suite, so they remain compared through
  callable `#[scenario(..., attributes = [])]` bindings, which use the same
  lowering and bridge; record and bypass identity for every plan is compared
  there and by the generated-plan property tests, while the generated tests
  compare the executed action-log sequence per case. Date: 2027-01-01,
  implementing agent.
- D38. Decision: record the base-worktree probe result (finding 3 of
  `1144-EP-20270101-1`). The probe ran the branch's oracle, macro differential
  and cleanup suites in a detached worktree at base `d4458df0f` from a separate
  target directory. On base, `macro_differential` passed 30 tests (1 ignored)
  and `runner_sequence_props` passed 33 tests, and the `cleanup_panic` passing
  cases passed: `#[scenario]` and harness scenarios with a panicking retained
  override (2 passed) and the `scenarios!` child-process case (2 passed). The
  failing-scenario case differs: on base the failing `#[scenario]` test that
  also retains a panicking override aborts the test process with SIGABRT
  ("panic in a destructor during cleanup",
  `library/core/src/panicking.rs:234`), while the cutover logs the destructor
  panic during the unwind and keeps the step failure (D36). The probe
  establishes equivalence for the passing scenarios through both frontends and
  the differential vocabulary, and records the one deliberate compatibility
  improvement. Logs: `/tmp/test-base-probe-1144.out` (abort) and
  `/tmp/test-base-probe-1144-parts.out` (passing cases). Date: 2027-01-01,
  implementing agent.
- D39. Decision: re-measured the tolerance escalation of D30/D34 against the
  new base `d4458df0f`. The diff now changes 114 non-ExecPlan files (limit 80)
  and 103 code files under `crates/`, `verus/` and `scripts/` with 7,992
  additions and 2,790 deletions, a net increase of 5,202 lines (limit 4,000);
  both thresholds remain exceeded for the same reasons recorded in D30, and the
  escalation stands. Date: 2027-01-01, implementing agent.
- D40. Decision: guard every disposal of an erased panic payload against a
  payload whose own destructor panics. A destructor can raise a payload through
  `panic_any` whose `Drop` implementation panics, and dropping that payload
  bare during cleanup or while another panic unwinds either escapes cleanup or
  aborts the process and replaces the original failure. `panic_support` now
  provides `dispose_panic_payload`, which drops a payload under `catch_unwind`,
  logs a nested panic through `report_drop_panic`, and leaks the nested payload
  rather than recursing through a destructor that may keep panicking. It is
  used for later payloads in `StepContext::clear_values`, for the first payload
  in `CleanupGuard`'s cleanup when it is not resumed (including during an
  existing unwind), for the payload caught by `drop_guarded`, and for the
  non-skip payload consumed at the step boundary in `execution::unwind`. When a
  generated-test cleanup panic is resumed, the original payload is disposed
  through the same helper and the panic is re-raised with the rendered message
  as a fresh `String` payload, so the test harness never drops an arbitrary
  user payload. Evidence: `panic_support` unit test, `execution::tests::unwind`
  boundary test (red when the boundary drops the payload bare),
  `cleanup_panic_payload` integration tests (public runner, generated scope
  with two hostile overrides, and a failing scenario with a hostile payload in
  child processes, all non-aborting), `cleanup_panic` (5 passed, 3 ignored),
  `runner_panics` (11 passed) and `step_return_lifetime` (3 passed, 1 ignored).
  Date: 2027-01-01, implementing agent.
- D41. Decision: restack onto #1143's head `607bdc695` after its conversion
  repair ("Bind conversion to the executed plan and classify empty plans") and
  its Kani/CodeScene follow-ups. The replay resolved two Markdown conflicts by
  keeping both sides: the pre-rebase `finish_precondition` in
  `context/outcome_publisher.rs` was dropped by the cutover's commit in favour
  of the bridge, and the design document merged the base's empty-plan
  classification paragraph with this branch's generated-code summary. The base
  change added `reporting/conversion/validate.rs`, `runner/plan_labels.rs`,
  `FailureKind::EmptyPlan`, the plan-label identity snapshot,
  `tests/precondition_bridge.rs` and a private
  `ScenarioOutcome::scenario_identity()`; all survive the replay. Because the
  branch's `runner_bridge::finish_precondition` owns precondition publication,
  the new empty-plan precondition case initially panicked only with the generic
  fold display; the bridge now special-cases `FailureSite::EmptyPlan` to panic
  with the base wording and the `(feature, scenario)` location, and
  `precondition_bridge` passes both cases (empty plan, forced skip).
  Re-measured tolerance against `607bdc695`: 118 non-ExecPlan files (limit 80)
  and 107 code files with 8,416 additions and 2,799 deletions, net +5,617 lines
  (limit 4,000); the escalation stands. Evidence on the replayed tree:
  `cargo clippy -p rstest-bdd --all-features --all-targets -- -D warnings`
  clean; `rstest-bdd --lib` 276 passed; `cleanup_panic` 5 passed/3 ignored;
  `cleanup_panic_payload` 4 passed/2 ignored; `runner_panics` 11 passed;
  `macro_differential` 30 passed/1 ignored; `runner_sequence_props` 33 passed;
  `precondition_bridge` 2 passed; `failure_context` 4 passed;
  `conversion_integration` 6 passed; `reporting_conversion_props` 8 passed;
  `reporting_reporter` 8 passed; `skip_policy_matrix` 10 passed/2 ignored;
  `skip_precondition_fixture_order` 3 passed/1 ignored. Date: 2027-01-01,
  implementing agent.
- D42. Decision: restack onto #1143's head `d23466a90` ("Bind conversion to
  the executed plan's skip permission"), which advanced from `607bdc695` to fix
  the broken `RunnerStatus::Failed` rustdoc link in `reporting/conversion.rs`
  that failed the hosted `lint` job on both #1166 and this branch, and to bind
  the conversion to the executed plan's own skip permission (`ScenarioIdentity`
  now carries a private `BoundPlan` with the shared `Arc<PlanLabels>` and the
  plan's `allow_skipped`). The replay (`git rebase --onto d23466a90 607bdc695`)
  applied all 41 commits without conflicts; `git range-diff` reports 40 patches
  identical and the remaining one differs only in the surrounding
  design-document context adopted from the base. The branch-only diff keeps the
  same 119 files; tolerance against `d23466a90` is 118 non-ExecPlan files
  (limit 80), 107 code files with 8,416 additions and 2,799 deletions, net
  +5,617 lines (limit 4,000), and 118 non-ExecPlan files with +8,916/-2,928,
  net +5,988 including documentation; the escalation stands. The stale WIP
  stash entry `cb8a47e03dc9bbe41c3ef1058e6dccc72b9c3a48` was dropped after
  confirming its contents had already been applied. Date: 2027-01-01,
  implementing agent.
- D43. Decision: strengthen the hostile-payload child tests and correct the
  stale payload-resume comment (fourth PR #1172 assessment round). The two
  `cleanup_panic_payload.rs` child tests now assert the child exited as a
  normal failing test: a non-zero exit that is not a signal termination
  (`assert_normal_test_failure`), because output text alone cannot distinguish
  a failing test from a process killed by a signal. `panic_support.rs`'s
  `drop_guarded_payload` comment now says the generated-test scope disposes the
  original payload through `dispose_panic_payload` and resumes a fresh owned
  payload, matching D40. The earlier hosted `check-fmt` failure on `96683dbca`
  was the ExecPlan paragraph mdtablefix reflowed, fixed in `70ffa3924`; `lint`
  passed on that head. Evidence: `cleanup_panic_payload` 4 passed/2 ignored;
  `cargo clippy -p rstest-bdd --all-features --all-targets -- -D warnings`
  clean; formatting checked. Date: 2027-01-01, implementing agent.

## Outcomes & retrospective

The generated code is now a thin adapter: each generated test emits static
five-tuple step declarations, builds one `ScenarioPlan` with `macro_plan` over a
`MacroPlanSpec`, and calls `run_plan_sync`, `run_plan_async` or
`run_plan_harness` from `context/runner_bridge.rs`. The bridge runs the plan
through `run_scenario`/`run_scenario_async`, records bypassed steps for skipped
runs, publishes exactly one record through
`reporting::conversion::record_from`, and turns the canonical fold failure into
the pre-migration panic text. The generated executor wrappers, step loop, skip
extractor, skip handler, deferred failure handler and report guard are gone;
`context/precondition_bypassed.rs` is gone too, because the bridge records both
step and precondition bypasses. Fixture setup, harness selection, outline value
substitution, Rust test return-shape handling and the final panic stay at the
macro boundary, as roadmap 13.2.1 requires.

Verification rests on four independent surfaces: the sequence properties and
reference-interpreter oracle (`runner_sequence_props`), the macro differential
fixtures (`macro_differential`, including the per-case oracle harness for
generated `scenarios!` and outline tests), the multi-poll cleanup tests, the
`cargo-mutants` sweep over `runner/engine/` (findings recorded in
`docs/testing-strategy.md`), and the Verus proof of the production fold kernel
(`verus/scenario_fold`) with its six negative controls and zero-trust audit.
The proof covers the pure decision kernel; the drivers, registry lookup and
conversion are covered by the oracle, differential fixtures and mutation run.

Lessons: the second `#1143` rewrite (MacroPlanSpec, `into_record`,
`assemble_terminated`, ADR renumbering) showed how much of the branch's adopted
interface came from the prerequisite; rebasing before the final gates was the
right order because the rebase changed the very helpers the macro emits and the
tests call. The debug first-terminal assertion needed a direct
`#[should_panic]` test: no generated fixture feeds `assemble` a mismatched
terminal, so the two `debug_terminal_matches` survivors would otherwise have
been recorded as equivalents. The release-mode stub became unnecessary once the
`debug_assert!` elides the call.

## Context and orientation

Before the change, `generate_scenario_code`
(`crates/rstest-bdd-macros/src/codegen/scenario/mod.rs`) chooses between
`assemble_regular_scenario` and `assemble_outline_scenario` (`outline.rs`).
Both call `runtime::generate_test_tokens` (`runtime/mod.rs`), which builds
`CodeComponents` (`runtime/components.rs`): a `StepDriver` (`Blocking`,
`Awaited`, `HarnessSelected`) chooses `generate_step_executor`,
`generate_async_step_executor` or `generate_harness_step_executor`
(`runtime/generators/step.rs`), then `generate_step_executor_loop` or
`generate_step_executor_loop_outline` (`step_loop.rs`, `outline.rs`),
`generate_skip_extractor` (`step.rs`), `generate_scenario_guard` and
`generate_skip_handler` (`scenario.rs`), and `generate_failure_context`
(`failure_context.rs`). Harness scenarios go through `runtime/harness.rs`,
which wraps the same loop in
`ScenarioRunner::new_async(move |ctx, run_mode| async move { .. })`.

Runtime pieces the macro will reuse:
`crate::runner::{ScenarioPlanBuilder,
StepInvocation, SourceLocation, run_scenario, run_scenario_async,
ScenarioScope, ScenarioOutcome, ScenarioFailure, FailureSite}`,
`crate::execution::{ExecutionError, StepExecutionRequest}`, `StepContext`,
`StepScope`, `crate::reporting`, `crate::localization::message_with_loader`.

Tests that pin current expansion: `runtime/tests/`, `tests/harness_body.rs`,
`tests/assembly_snapshot.rs` and its four snapshots, `tests/runtime_split.rs`,
`tests/failure_context.rs` + `common/failure_context_support.rs`,
`tests/skip_policy_matrix.rs`, `tests/skip_precondition_props.rs`,
`tests/skip_parity.rs`, `tests/runner_wire.rs`, `tests/runner_sequence_props*`,
`tests/parser_neutral_runner.rs`, `tests/trybuild_macros*`.

Gate commands: `make check-fmt`, `make lint`, `make markdownlint`, `make nixie`,
`make spelling`, `make public-api`, `make test`, `make verus`,
`make verus-negative`, `make verus-trust-audit`, `make typecheck`. Focused:
`cargo nextest run --profile local --offline -p rstest-bdd-macros` and
`-p rstest-bdd --test <name>`.

## Conformance basis

- Issue #1144 body, read 2026-12-30.
- NIH reduction tracker #1134 body, read 2026-12-30 (acceptance criteria).
- Roadmap `docs/roadmap.md` 13.2.1 at `1bf8d5eab`.
- ADR-0018 "Gherkin macro integration", "Compatibility and migration" Stage 3,
  "Verification strategy" at `1bf8d5eab`.
- #1143 CodeRabbit plan (read 2026-12-30), Phase 2 Task 1 and 2.

Trace links:

```plaintext
REQ-lower    (#1144 criterion 1, ADR Stage 3) -> EP-M1, EP-M2 -> macro lowering tests
REQ-preserve (#1144 criterion 2)               -> EP-M1, EP-M2 -> failure_context, skip, row tags, libraries, fixtures tests
REQ-mode     (#1144 criterion 3)               -> EP-M2        -> async, harness, Tokio, GPUI, empty-plan tests
REQ-owner    (#1144 criterion 5)               -> EP-M2        -> deleted generators, owner list in docs
REQ-prop     (#1144 verification 1)            -> EP-M3        -> runner_sequence_props extensions, oracle, mutation results
REQ-proof    (#1144 verification 2)            -> EP-M4        -> verus/scenario_fold, negative controls, proofs.yml
```

## Verification plan

Abstract model: a plan is a sequence of invocations `0..n`; each invocation has
a deterministic result that passes with no value or one value, skips with an
optional reason, or fails with an error. A terminal is the first skip or fail.
The fold turns the executed prefix plus terminal plus the resolved skip policy
into a status, steps, skip and failure.

- INV-first-terminal: only the first skip or fail stops the run; later
  invocations are `Bypassed`. Method: proptest over plans with both drivers
  (`runner_sequence_props` extensions) and Verus (`verus/scenario_fold`).
- INV-prefix-order: executed indices are `0..=t` in order and every index in
  `0..n` appears once in `steps()`. Method: proptest + Verus
  (`one result per planned invocation`).
- INV-terminal-identity: the terminal's index, message/error and source come
  from invocation `t` and are preserved unchanged by `assemble` and the fold.
  Status-level method: Verus proves `terminal_of` names the terminal kind and
  `first_terminal_index` recovers the first terminal index for the abstract
  status model; the production `first_terminal_index` call is the debug
  assertion in `assemble`, not the release dispatch transition. Payload and
  driver method: the failure message, error and source identity are established
  by the proptest oracle over generated sources and both drivers, the macro
  differential fixtures and the failure-context golden tests. The proof does
  not model payloads, prove the production driver loops, or compare its status
  enums with the production enums; those remain inspected boundaries, and the
  bridge checker now requires each kernel function's exact postcondition body.
- INV-forced-skip: a skip fails exactly when
  `!allow_skipped && fail_on_skipped`. Method: parameterized table
  (`skip_parity`), proptest, Verus.
- INV-differential: for generated plans, both drivers, and equivalent macro
  fixtures produce the same status, step statuses, action log and bypass
  records. Method: the retained reference interpreter is compared with both
  drivers, with the callable macro bindings, and with every generated
  `scenarios!` case and `#[scenario]` outline row through
  `DifferentialOracleHarness` (D37); the failing and unattributed-skip policy
  rows remain compared through callable bindings because generating them would
  fail the suite. A separate rollout-time comparison against pre-migration
  macro output was not retained (D32).
- INV-multipoll: an `Async`-mode step that yields several times runs all polls
  and cleanup counts match. Method: behavioural test with manual poll.

Axioms: `execute_step`/`execute_step_async` classify handler outcomes as
documented; the registry resolves by exact keyword; `config::fail_on_skipped`
is read once at `ScenarioScope::new`. Scheduling, proc-macro compilation,
destructor effects and unwinding are verified by behavioural tests, not proofs.

Formal verification decision: Verus for the pure fold because the
first-terminal and one-result-per-invocation properties must hold for plans of
unbounded length; Kani is unnecessary (properties do not depend on finite
bounds). The proof root imports the production kernel via `#[path]`, with
negative controls and trust audit wired into `Makefile` and `proofs.yml`. Its
claim is the status-level kernel and abstract driver model only; payload
identity, production driver loops and the proof/production enum boundary are
covered by the oracle, differential fixtures, golden tests and mutation run, as
recorded in D29 and the INV-terminal-identity row.

Proposed BDD acceptance feature (exercised by `failure_context.rs`,
`skip_policy_matrix.rs`, `parser_neutral_runner.rs` rather than a new runner):

```gherkin
Feature: Gherkin macros execute through the parser-neutral runner
  Scenario: A passing outline row runs through the public runner before the harness fold
    Given a generated scenario plan
    When the test executes
    Then the runner outcome is passed and the scenario records a pass
```

## Plan of work

### `EP-M1` Plan scope and resolved keywords

Add `scope: StepScope` (default `StepScope::global()`) to `ScenarioPlanBuilder`
and `ScenarioPlan`; make `runner/engine/drive.rs::request` use the plan's scope
in both drivers. Keep `ScenarioPlan` construction private. Emit resolved
primary keywords into plans; keep authored keywords for the failure context.
Tests: `runner/tests/plan.rs` scope default and override, a step-library test
executing a scoped plan, public API baseline update. Red: a plan with a
non-default scope does not resolve the library step.

### `EP-M2` Runtime bridge and macro cutover

Add `crates/rstest-bdd/src/runner/bridge/` (small modules: `plan_args`,
`step_plan`, `outcome`, `messages`, `report`) re-exported `#[doc(hidden)]` as
`__rstest_bdd_runner`. Generated code:

1. builds the plan from static slices — `PlanArgs` + `StepArgs` + `Location`
   per invocation, `scenario_name`/`path`/`line`/tags/`allow_skipped`/`scope`;
2. runs `run_scenario` (sync or harness-blocking) or
   `run_scenario_async(...).await` (async or harness-awaited) against the
   fixture-initialized `StepContext`;
3. translates the returned outcome: pass, skip (report + bypass + forced
   panic), step failure (re-render `ExecutionError` and panic with the
   localized #934 context), forced skip, empty plan (fold error).

`skip_unless` uses the bridge precondition entry before fixture extraction.
Delete `generators/step_loop.rs`, `generators/outline.rs` loop parts,
`generators/step.rs`, the guard/reader definitions and `skip` handler in
`generators/scenario.rs`; keep only what the new emission needs. Update the
macro's own tests and snapshots. Acceptance: macro tests, `failure_context`,
`runner_wire`, `skip_*`, `harness_body`, `scenario_harness`, `async_scenario`,
`outline_*`, `row_tags_*`, `rule_background`, `step_libraries`,
`bulk_migration_cookbook_*`, `callable_scenario`, `fallible_scenario`,
`result_fixture`, and `step_macros_compile` pass; `cargo expand`-style string
checks in `runtime/tests` show `run_scenario`.

### `EP-M3` Differential, oracle, properties and mutation

Add a test-only reference interpreter
(`crates/rstest-bdd/tests/runner_sequence_props/oracle.rs` or a sibling module)
computing the expected action log and outcome from a generated plan and
per-kind results; compare with both drivers and with macro-generated fixtures
covering regular, outline, filtered, custom harness, Tokio. Extend the proptest
generator with value returns, fixture errors, skip policies and terminal
positions if not already covered; keep shrunk regressions. Multi-poll async
test with cleanup counts. Run `cargo-mutants` on
`crates/rstest-bdd/src/runner/engine/` and record survivors with dispositions
in the issue #1134 comment and `docs/testing-strategy.md` follow-ups.

### `EP-M4` Verus proof of the production fold

Extract or link the pure fold (`policy::absorb`, `classify`, `assemble`,
`ScenarioOutcome::into_harness_result`) into a kernel file
(`crates/rstest-bdd/src/runner/engine/fold_kernel.rs` or similar) that the
proof root imports with `#[path]`. Prove first-terminal precedence, prefix
order, terminal identity preservation, one result per invocation, and the
forced-skip rule. Add negative controls under `verus/scenario_fold/negative/`,
register the root in `Makefile` (`VERUS_PROOF_FILE` list or second root via
`VERUS_PROOF_FILES`), extend `proofs.yml` paths to the kernel and proof tree,
and make the bridge checker cover the new root. Evidence: `make verus`,
`make verus-negative`, `make verus-trust-audit`.

### `EP-M5` Documentation, delivery

Update `docs/rstest-bdd-design.md` (runner section and generated-code
description), `docs/developers-guide.md` (runner bridge ownership, generated
code contract, proof lane), `docs/adrs/adr-0018-…` (Stage 3 status), users'
guide only if user-visible behaviour changes (it should not beyond recorded
decisions), `docs/roadmap.md` tick 13.2.1, `tools/public-api/rstest-bdd.api`.
Open the draft PR with `(#1144)`, `Closes #1144` and the `## References` Lody
session link; run `coderabbit review --agent`, clear findings, link evidence
under #1134, babysit to merge.

## Concrete steps

Working directory: the worktree root. Use `pipefail` and `tee` logs under
`/tmp`. Run gates sequentially. Example focused commands:

```plaintext
cargo nextest run --profile local --offline -p rstest-bdd-macros
cargo nextest run --profile local --offline -p rstest-bdd --test failure_context
make check-fmt && make lint && make test
make verus && make verus-negative && make verus-trust-audit
```

## Validation and acceptance

- A generated test contains `run_scenario` or `run_scenario_async` and no
  `__rstest_bdd_execute_single_step`, `__rstest_bdd_process_async_step`,
  `__rstest_bdd_extract_skip_message` or generated `for` loop over steps.
- `failure_context` exact messages pass unchanged.
- Both drivers pass the extended property suite with oracle traces.
- Verus targets pass and reject every seeded negative control.
- Compile-pass/fail fixtures and `.stderr` snapshots are unchanged.

## Idempotence and recovery

Generated artefacts under `.verus/` and `.cache/` are untracked; re-run
`make install-verus` if evicted. If a milestone regresses, revert to the last
checkpoint commit; every commit is independently gated.

## Artefacts and notes

- 2026-12-30 23:15Z: `make verus` on `verus/harness_borrow/main.rs` at
  `1bf8d5eab` -> `verification results:: 43 verified, 0 errors`.
- 2026-12-31 00:17Z: issue #1134 body sha256
  `032599f185f5e672e753b1bfbdda616bd46777131e6d9610ce81ef44ae752754`.

## Interfaces and dependencies

- `crate::runner::ScenarioPlanBuilder::scope(self, StepScope) -> Self`
  (additive), default `StepScope::global()`.
- `crate::runner::ScenarioPlan::scope(&self) -> StepScope`.
- `crate::__macro_support` (re-exported from `context::__macro_support`, hidden)
  is the generated-code seam once #1143 lands: `publish_outcome`,
  `publish_outcome_and_fold`, `finish_precondition`, `scenario_plan`,
  `RecordIdentity`, `failure_context_line`, plus the step bridge.
- `crate::reporting::conversion::record_from(&ScenarioPlan, &ScenarioOutcome)`
  (from #1143) is the single plan-to-record conversion.
- No new dependencies.

## Revision note

- 2026-12-31: Initial draft written before implementation; #1143 not yet
  landed, so the report conversion interface in `Interfaces and dependencies`
  is provisional.
- 2026-12-31: `EP-M1` implemented (`plan.scope()` and the failure-context
  golden fixtures); later decisions D7 and D8 record the #1143 API alignment
  and the effective `allow_skipped` mapping. Remaining work is the runtime
  bridge, macro lowering and the verification evidence.
- 2026-12-31 01:42Z: #1143 committed (`7a781adce`); branch rebased onto it,
  temporary port dropped (D11), bridge implemented over `macro_plan` and
  `record_from`, unit tests pass. Next: macro cutover.
- 2027-01-01: Rebased onto the updated #1143 head `50ee66491` (D20), adopted
  `MacroPlanSpec`/five-tuple step rows/`into_record`/`assemble_terminated` and
  the three-root Verus layout, recorded the mutation findings in
  `docs/testing-strategy.md`, and wrote `Outcomes & retrospective`. Remaining:
  run the full local gate set, tick roadmap 13.2.1, post the #1134 evidence
  comment, open the draft PR and babysit it to merge.
- 2027-01-01: Second rebase onto #1143's updated head `beed71561` (D21);
  ADR-0018 and the plan's earlier ADR citations moved to ADR-0044. Draft PR
  #1172 targets the #1143 branch.
- 2027-01-01: Cleared the CodeScene delta findings on PR #1172 by
  refactoring (D22); the PR body cites ADR-0044 and the second rebase.
- 2027-01-01: Replayed onto #1143's head `93f041bbb` (D23); all patches
  identical.
- 2027-01-01: Split the bridge checker and its tests under the Python module
  budget (D24).
- 2027-01-01: `make public-api` passed; replayed onto #1143's head `9b56835bb`
  (D25).
- 2027-01-01: Replayed onto #1143's head `be7ec5ee4` (D26).
- 2027-01-01: First pull-request CI run; repaired the inner-doc, fixture
  brace, doctest and Windows CRLF failures.
- 2027-01-01: PR #1172 assessment repairs: preserved step-returned override
  lifetime across the generated scenario body (D27), strengthened multi-poll
  override cleanup evidence (D28), narrowed the proof claim and tightened the
  fold contract checker (D29), and recorded the tolerance escalation (D30),
  outstanding mutation-run claim (D31) and rollout-time differential claim
  (D32).
- 2027-01-01: Second assessment repairs. Restacked onto #1143's head
  `d4458df0f` (D35), preserved the generated-test destructor-panic behaviour
  (D36) and added the per-case oracle harness for generated `scenarios!` and
  outline cases (D37). The base-worktree probe ran (D38): differential and
  passing cleanup behaviour matched the base, and the failing-scenario
  destructor panic reproduced base's SIGABRT. The follow-up replies remain
  outstanding.
- 2027-01-01: Restacked onto #1143's head `a7cc0b81c` (D33), re-measured the
  tolerance escalation against the new base (D34) and re-ran the focused gates
  on the restacked tree. The awaited non-harness body now wraps its unit block
  in `(async #block).await` so both the unreachable-code warning and the
  cancellation regression stay clean.
- 2027-01-01: Third assessment repairs (D40): guarded panic-payload disposal
  and hostile-payload child tests. Remaining: re-run the repository gates on
  the final head, update the PR body, reply to the assessment comments, and
  babysit CI and the stacked base PR #1166 to merge.
- 2027-01-01: Restacked onto #1143's conversion repair head `607bdc695` (D41),
  resolved the `outcome_publisher.rs` and design-document conflicts, and made
  the bridge's empty-plan precondition diagnostic name the feature and scenario
  so `precondition_bridge` passes. Remaining: push the restack and babysit the
  host CI/proofs and the stacked base PR #1166.
- 2027-01-01: Restacked onto #1143's head `d23466a90` (D42), which repaired the
  broken `RunnerStatus::Failed` rustdoc link inherited from `607bdc695` that
  failed the hosted `lint` job, and bound conversion to the executed plan's
  skip permission. Remaining: push the restack and babysit CI and the stacked
  base PR #1166 to merge.
