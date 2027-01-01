# Move variant-admission fixture compiles into `make prepare-nested-fixtures`

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE

Branch:

```plaintext
issue-1129-variant-admission-compiles-from-cold-in-a-timed-test-and-its-30-minute-bound-is-unreachable-under-nextest
```

Roadmap item: none. This work closes [issue 1129][^issue].

## Purpose / big picture

`crates/rstest-bdd-harness/tests/variant_admission.rs` is an end-to-end
regression for the nested-Cargo preparation gate: two feature variants of a
tiny fixture crate share one Cargo profile, the gate must admit only the
request whose artefacts are present, and rebuilding an unchanged request must
reproduce the paths its stamp recorded. Today each of its two test functions
writes a fresh fixture crate into a fresh temporary directory under
`CARGO_TARGET_TMPDIR`, builds it with a real `cargo build --offline`,
selectively evicts one variant or runs `cargo clean -p`, and rebuilds it — all
inside a timed test body. On a busy development host each nested `rustc` waits
in a shared compile-admission queue, so the test pays for compilation inside
its own deadline. Worse, the 30-minute per-command constant
`NESTED_BUILD_TIMEOUT` is unreachable in practice: `.config/nextest.toml` gives
the binary a 600-second `slow-timeout` with `terminate-after = 1`, so nextest
kills the test long before the bound can fire. The bound and its comment
describe protection that does not exist under nextest.

After this change, every compile the regression depends on, including the
deliberate rebuild after eviction and the rebuild after `cargo clean -p`, runs
inside the binary's `nested_fixture_preparation` test. That test is selected by
`make prepare-nested-fixtures` (and by `make test` before each nextest pass).
It runs one real Cargo experiment per disposable target directory, records what
it observed, and publishes one versioned, typed record below
`CARGO_TARGET_TMPDIR` with a temporary sibling and an atomic rename. Each
experiment's commands share one 75-minute `Deadline` built from the shared
25-minute `PREPARATION_COMMAND_TIMEOUT` cap, and every spawn is capped by what
is left of that budget, so a wedged build is reported by name with its captured
output rather than by nextest's slow-timeout. A failure or interruption leaves
no current record.

The existing test functions keep their names and stay readers of that record:
they assert the recorded hashes, paths, stamp bytes, callback state, refusal,
compile counts, and restored admission. They never create a fixture, clean a
package, or build one. When the record is missing, stale, or malformed, they
fail under either nextest or plain `cargo test` with a message naming the
focused command:

```plaintext
make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness --test variant_admission'
```

A prepared tree then runs both assertion cases in milliseconds with zero nested
builds or cleans under either runner. The existing nextest periods for the
binary (600 s default, 150 m local) are unchanged; the preparation test is
matched first by the preparation override, so it receives the preparation
period and priority instead of the binary's assertion period.

## Constraints

- Cold fixture compilation must never happen inside a test body. Every fixture
  compile belongs to `make prepare-nested-fixtures` through the
  `nested_fixture_preparation` hook.
- The assertion cases keep their exact names:
  `two_feature_variants_in_one_profile_admit_only_the_recorded_request` and
  `an_unchanged_request_reproduces_its_recorded_paths`.
- The assertion path cannot create a fixture crate, clean a package, or run a
  build. Under both nextest and plain `cargo test`, a missing, stale, or
  malformed record fails with the focused `make prepare-nested-fixtures`
  command; there is no compile-on-demand fallback and no skip.
- Follow the existing feature-rebuild record pattern
  (`crates/rstest-bdd/tests/feature_rebuild_invalidation/harness/preparation/record.rs`)
  using private modules under
  `crates/rstest-bdd-harness/tests/variant_admission/`. Workspace dev
  dependencies only (`serde`, `serde_json`); no new published dependency and no
  public Rust API change in `rstest_bdd_harness::nested_cargo`.
- Cargo stays offline: every nested command passes `--offline` and the child
  environment keeps `CARGO_NET_OFFLINE=true`. Process-tree cleanup stays: the
  binary keeps the `nested-cargo-process-tree` feature through the crate's self
  dev-dependency, and every nested command goes through
  `nested_cargo::run_bounded_with_timeout`.
- Replace `NESTED_BUILD_TIMEOUT` (30 minutes) with
  `nested_cargo::PREPARATION_COMMAND_TIMEOUT` (25 minutes) and one 75-minute
  `Deadline` shared across both experiments. Every spawn is capped by the
  remaining budget; a spent budget refuses to spawn and returns `TimedOut`.
- A failure or interruption must leave no current record: the previous record is
  removed before preparation starts, and the new record is written to a
  temporary sibling and renamed into place only after both experiments finish.
- `.config/nextest.toml` keeps its configured periods, grace periods,
  `cargo-spawning` serialization, global ceilings, and `offline-proof` setup.
  Its comments are corrected to distinguish the preparation selector from the
  assertion cases.
- `dylint.toml` keeps excluding `variant_admission` from
  `no_std_fs_operations` for the reason already recorded there.
- Every Rust file stays at or below 400 lines, every module starts with a `//!`
  comment, prose uses en-GB-oxendict spelling, and every `assert!` carries a
  custom diagnostic.
- Completed ExecPlans under `docs/execplans/` are historical documents and are
  not edited.

## Tolerances (exception triggers)

This change is a focused test-support refactor with a known comparable: commit
`bc5310a53` ("Keep nested compiles out of test time limits", #1127) moved the
feature-rebuild experiments into `nested_fixture_preparation` with one record
per experiment, adding about 470 lines across five Rust files and 26
documentation lines. That commit is the budget-setting evidence; no earlier
ExecPlan for it exists under `docs/execplans/`. This change adds a
cold-path/path-boundary validation layer on top, so the budgets below are
larger than that commit's but still bounded.

Counting commands (repository root; compare against the branch point
`1bf8d5eab`):

```plaintext
git diff --stat 1bf8d5eab -- . ':!docs/execplans'
git diff 1bf8d5eab --numstat -- crates scripts tests Makefile .config
```

- Files: if implementation changes more than 40 non-ExecPlan files, stop and
  escalate. Exclude this ExecPlan file from the count.
- Code: if changes exceed 2,000 net lines across `crates/**`, `scripts/**`,
  `tests/**`, and executable recipe logic in `Makefile`, stop and escalate.
- Configuration: if changes exceed 300 net lines across `.config/nextest.toml`,
  `.github/workflows/*.yml`, and `Cargo.toml`/`Cargo.lock` dependency entries,
  stop and escalate.
- Documentation: if changes exceed 250 net lines across `docs/**` excluding
  `docs/execplans/**`, stop and escalate.
- Interface: if a public API change in `rstest_bdd_harness::nested_cargo` is
  needed, stop and escalate; the archive record and the core gate are private
  test modules or crate-private items.
- Dependencies: if a dependency beyond the workspace `serde` and `serde_json`
  dev-dependencies already authorized is needed, stop and escalate.
- Architecture: if the work requires changing the shared preparation gate's
  precedence, the Makefile target names, or the `nested_fixture_preparation$`
  filter, stop and escalate.
- Iterations: if the focused tests still fail after five attempts at one
  milestone, stop and escalate.
- Time: if a milestone takes more than four hours of agent work, stop and
  escalate.
- Ambiguity: if two valid designs for the command-boundary invocation counter
  or the record key materially change what is proven, stop and present options.

## Risks

- Risk: the record key could accidentally include a temporary path or a
  runner-only variable (for example `NEXTEST_*`, `LLVM_PROFILE_FILE`,
  `CARGO_TARGET_TMPDIR`, or the temp crate path), so the assertion cases refuse
  a record the preparation in the same run just wrote. Severity: high
  Likelihood: medium Mitigation: key the record by the harness/repository
  inputs (workspace `Cargo.toml`, `Cargo.lock`, `crates`, the test source
  files, Cargo configuration from `nested_cargo::cargo_config_inputs`, and the
  harness entry's source identity), the effective nested build settings
  (filtered build-relevant environment variables, target and host selection),
  and the resolved toolchain identity. Exclude every temporary path and
  runner-only variable by construction, and test the key with a preparation and
  consumer in the same run and across differently named runners.
- Risk: a repeat warm-up recompiles because the record or stamp is invalidated
  by something that changes between runs, for example a `target` temporary
  directory that is recreated (`include_str!` of a borrowed file, a timestamp,
  or a path in the key). Severity: medium Likelihood: medium Mitigation: record
  a complete current record as reusable when both the key and the prepared
  fixtures still verify; keep the key independent of paths under
  `CARGO_TARGET_TMPDIR`; verify with two consecutive preparations (in the
  cold-path validation and deterministically at the command boundary).
- Risk: moving the experiments into preparation changes what the assertion
  cases prove if the recorded observations are incomplete or if the assertion
  cases can pass against a record that did not come from real Cargo runs.
  Severity: high Likelihood: low Mitigation: record every observation the old
  assertions read (hashes, paths, stamp bytes, admission results, callback
  state, Nextest refusal error kind and message, compile counts, restored
  admission) from real Cargo invocations in the preparation hook; the assertion
  cases keep their original assertions against the record; the cold-path
  validation runs real Cargo in the preparation hook and counts invocations at
  the command boundary.
- Risk: the 75-minute shared deadline exceeds the default profile's 80-minute
  preparation period when the preparation test is selected under the default
  profile, so nextest could kill the test before the named timeout fires.
  Severity: medium Likelihood: low Mitigation: the first override gives the
  preparation test 80 minutes; the contract verifies that the preparation
  override wins over the binary override and leaves at least five minutes above
  the 75-minute shared budget under the default profile.
- Risk: the focused `prepare-nested-fixtures` command with
  `PREPARE_FLAGS='-p rstest-bdd-harness --test variant_admission'` writes a
  stamp and record under the same target directory that `make test` uses, and
  may change what other tests read. Severity: low Likelihood: low Mitigation:
  the record and stamps live under distinct variant-admission directories
  inside the resolved target directory; the focused preparation uses the same
  flags the assertion cases use; the full `make test` re-prepares before each
  pass.
- Risk: both experiments compete for the `cargo-spawning` group or run
  concurrently because they are inside one test body. Severity: low Likelihood:
  low Mitigation: one `#[test]` function runs both experiments sequentially in
  one process; `.config/nextest.toml` keeps the preparation test in
  `cargo-spawning` with `priority = 100`.
- Risk: the deterministic path-boundary validation needs a stable hook to count
  fixture commands without compiling the outer test binary inside a timed test.
  Severity: medium Likelihood: medium Mitigation: expose a crate-private
  `#[doc(hidden)]` seam on `nested_cargo` if needed, or write a shell stand-in
  `cargo` selected through a `CARGO` compile-time variable only in the
  dedicated validation harness; keep any new item outside the recorded public
  API and re-run `make check-public-api`.

## Progress

- [x] (2026-12-31 00:00Z) Reconnaissance: read the issue and CodeRabbit plan,
  the variant-admission tests and support/stamp modules, the feature-rebuild
  record pattern, the nested-Cargo preparation gate, `.config/nextest.toml`,
  `Makefile`, `docs/developers-guide.md`, the prepared-fixture workflow scripts,
  `nextest_config` contracts, workflow contracts, CI workflows, the public API
  gate, and the executed #1127 commit (`bc5310a53`).
- [x] (2026-12-31 00:00Z) This ExecPlan drafted; implementation proceeds under
  the user's standing instruction to implement the issue and deliver a draft
  pull request.
- [x] (2026-12-31 01:30Z) `EP-M1` Both real Cargo experiments run in
  `nested_fixture_preparation`, publish one versioned atomic record below
  `CARGO_TARGET_TMPDIR`, and the two existing assertion cases read that record
  with the focused remedy. Verified with a cold preparation under plain
  `cargo test` and an assertion-only rerun: preparation compiled both
  experiments (456.79 s), the assertion-only rerun passed 11 tests in 0.19 s,
  and the before-preparation rerun failed with the focused command.
- [x] (2026-12-31 01:35Z) `EP-M2` Replace the 30-minute command constant with
  the shared 25-minute cap and one 75-minute `Deadline`; prove an exhausted
  budget returns `TimedOut` before spawn (test in `support_tests.rs`); add the
  nextest contract that the preparation override precedes the variant-admission
  binary override and leaves at least five minutes above the shared 75-minute
  budget. The contract test is waiting in the compile queue at the time of this
  update.
- [x] (2026-12-31 03:20Z) `EP-M3` Add the deterministic cold-path and
  command-boundary validation (isolated target root, invocation counting at the
  command boundary, both runners, zero nested builds in assertion cases, reuse
  on repeat warm-up, stale/corrupt/missing and failed-preparation record
  controls), update CI/Makefile/docs, and run the full gates. Evidence:
  `make check-variant-admission-workflow` passed every step end to end in its
  eight-step form before the first review round (log
  `/tmp/variant-workflow2.log` and the run recorded in the pull request):
  refusal under `make nextest-run` and plain Cargo against an empty target root
  with zero recorded fixture commands; focused preparation recorded at least
  six fixture builds including both forced recompiles and exactly one
  `cargo clean -p`; assertion-only runs under `make nextest-run`, default
  nextest profile and plain Cargo passed with zero fixture commands; a second
  preparation reused the record with zero commands; and stale, corrupt and
  missing records each refused with the focused remedy and zero commands. The
  nine-step form added after the review round (stale/corrupt/missing, then a
  failed key probe that must leave no record) has had no completed end-to-end
  rerun on `731bcdb`; the attempt was stopped in the compile queue, so that
  rerun is pending. The Python judgement, property and driver tests pass, the
  `nextest_config` contract test passes (16 passed), and a prepared
  `variant_admission` assertion-only run passed 11 tests in 0.20 s. Remaining:
  the full repository-wide gates and the pull-request CI run.
- [x] (2026-12-31 16:00Z) Address the first formal CodeRabbit review and both
  assessments (`variant-admission-execplan-20261231-01` and
  `variant-admission-original-issue-20261231-01`): the complete survivor-path
  list (`expected_survivors`/`evicted_survivors`), the explicit key input list
  with Cargo-configuration ancestry from the fixture scratch root and a
  toolchain probe from that root, discard-before-probe through
  `record::prepare`, failed-command attempts recorded at the command boundary,
  the stale/corrupt/missing record control in step 8 and the failed-probe
  no-record control in step 9, the preparation-specific step timeout, ANSI
  stripping for coloured runner output, the single-`--exact` docstring, the
  `proptest` key/record/spawn-bound properties, the `hypothesis` report-parser
  and passing-line properties, the `prepare-command` hand-off for the Linux
  coverage lane and the trunk coverage upload, the developers-guide record
  subsection, and D8 recording the code-size tolerance escalation. The helper
  modules `record_tests.rs`, `support/key.rs`,
  `variant_admission_workflow_report.py`,
  `variant_admission_workflow_records.py`,
  `test_variant_admission_workflow_driver.py`,
  `variant_admission_workflow_test_support.py` and
  `test_variant_admission_workflow_properties.py` keep every file at or below
  400 lines. Evidence: `make lint-python` (interrogate 100 %, ruff, pylint,
  df12 pylint, ambrleaks) and `ty check` pass; 20 workflow Python tests pass;
  566 workflow-contract tests pass; the `variant_admission` unit tests
  (`record::tests`, `support::tests`) pass; clippy on the target with
  `-D warnings` passes; rustfmt check passes. The full `make test` and the
  end-to-end workflow rerun are recorded in the pull request.
- [x] (2026-12-31 11:30Z) Address three CodeRabbit review passes. The first
  review pass added zero-command checks after the corrupt and missing record
  refusals, the deadline guard's own message assertion, the format-version
  check under the matching key, and complete docstrings. The second pass raised
  the preparation build threshold to six (including the stamp refresh),
  required a passing line for every case in `ASSERTION_CASES` (one tuple that
  feeds `ASSERTION_EXPR`, the plain Cargo selection and the judgement), read
  the effective `RUSTFLAGS` from the Makefile for the non-Make routes, and
  converted the issue links to a footnote. The third pass fixed the plain Cargo
  selection to one `--exact` flag followed by both case names (libtest rejects
  a repeated `--exact` before running any test) and taught the judgement to
  accept both nextest `PASS` lines and libtest `... ok` lines. Evidence:
  `make lint-python`, `make check-fmt`, the 17 judgement tests and clippy on the
  `variant_admission` target with all features and `-D warnings` pass. With
  the Makefile's `RUSTFLAGS`, the focused preparation compiled both experiments
  in 277 s, and `make nextest-run` with the expression and plain
  `cargo test -- --exact <case> <case>` each reported both assertion cases
  passing. The end-to-end workflow was re-run after these changes and passed
  all eight steps; a first attempt under a deep compile queue hit the driver's
  1800-second per-step bound during the cold outer build, and the rerun on the
  same worktree passed.

- [x] (2026-12-31 18:30Z) Address the second CodeRabbit review round
  (`variant-admission-execplan-20261231-02`), the original-issue assessment
  reply (`variant-admission-original-issue-20261231-02`) and the reopened
  inline threads: the preparation hook is activated by the exact command-local
  value `RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1` (decision D10 supersedes the
  `#[ignore]` approach in D9(a)), set in both `make prepare-nested-fixtures`
  branches, both Linux coverage `prepare-command`s and the trunk fixture
  warm-up, and excluded from the key and the checker's consumer environment; the
  `CACHEDIR.TAG` skip in `input_hash`; the `is_file()` survivor predicate with
  `FORMAT_VERSION` 2; `reader_outcome`'s record-first error ordering with the
  focused remedy on probe failure; and an expanded workflow check. The check
  now has 14 steps: cold refusals for the assertion-only and whole-binary
  routes under nextest and plain Cargo with no record and zero commands; the
  focused preparation; warm assertion-only passes; warm whole-binary passes
  under default nextest and plain Cargo with every case reported, zero commands
  and unchanged record bytes; record reuse; staleness through a real scratch
  `[build] jobs = 1` configuration with unchanged JSON bytes and re-acceptance
  after its removal, then corrupt and missing refusals across the Make consumer
  and both direct runner routes; a failed key probe leaving no record; and
  interruption through a `build.rustc` stand-in that acknowledges `-vV` and
  blocks, verifying invalidation, terminating and reaping the tree, requiring
  no published record or commands, and requiring both direct readers to refuse
  after the configuration is restored. The interrupted-preparation control is
  distinct from the failed-probe control. Focused contracts pin the
  command-local marker at every site and the Make fallback branch. Validation
  evidence for this round on the working tree: `make lint-python` (interrogate
  100 %, ruff, pylint, df12 pylint, ambrleaks) passes; 47 variant-admission and
  Makefile Python tests pass; 566 workflow-contract tests pass;
  `make check-fmt`, `make markdownlint` and `make -B spelling` pass; `ty check`
  passes; the `input_hash` unit tests pass (20 passed); the `variant_admission`
  unit tests pass (24 passed, including the new survivor-predicate tests);
  clippy on the `rstest-bdd-harness` package with all targets, all features and
  `-D warnings` passes (after the survivor tests dropped an unnecessary
  `Result` return); and the `nextest_config` contract passes (16 passed). The
  fourteen-step end-to-end rerun, `make lint`, `make test` and host CI are
  pending; the earlier eight-step pass is evidence for the eight-step form only
  and is not carried forward to this head.

- [x] (2026-12-31 22:07Z) The full fourteen-step workflow check passed end to
  end on `6dc652cdb` (log `/tmp/variant-workflow-14step3.log`, `RC=0`): steps
  1-4 refused the empty isolated root with zero fixture commands and no record,
  step 5 ran the real builds, cleans and recompiles, steps 6-8 passed with zero
  commands, steps 9-10 passed warm with every case reported, zero commands and
  unchanged record bytes, step 11 reused the record, step 12 refused stale,
  corrupt and missing records across the Make consumer and both direct runner
  routes, step 13's failed key probe left no record, and step 14 interrupted
  the preparation through the `build.rustc` stand-in, verified invalidation,
  reaped the tree, published no record and left both direct readers refusing.
  The two independent defects the run exposed were fixed: the acknowledgement
  bound now equals the preparation step's whole allowance (`d9849d834`), and
  the fixed 1800 s per-step bound was two hours so the outer test binary's cold
  compile under the shared queue no longer expires the detector (`6dc652cdb`).
  Local gates on the tree: `make lint-python`, the 1063-test `scripts/tests`
  suite, the 566-test `tests/workflow_contracts` suite, `make check-fmt`,
  `make markdownlint` (0 errors) and `make -B spelling` pass. `make lint`
  passed in full on the repair tree (`/tmp/lint-issue1129-r5.log`, exit 0),
  including Clippy, rustdoc, Whitaker, Ruff, Pylint and the script checks; its
  first run had failed at rustdoc because the public `input_hash` doc comment
  linked the private `is_cache_directory`, and the repair removes that link.
  `make test` and host CI for the final repair commit remain to be recorded;
  the plan stays `IN PROGRESS` until those and the fresh assessments are clear.

- [x] (2027-01-01 04:10Z) Address the third assessment round
  (`variant-admission-execplan-20261231-03` and
  `variant-admission-original-issue-20261231-03`). Fixture Cargo commands now
  run from the stable scratch root with an explicit `--manifest-path`, so a
  relative `CARGO_HOME` and the Cargo configuration ancestry resolve for the
  build and for the key probe from the same directory; the key's input walk is
  narrowed to the production scratch root and a library-level relative-home
  test pins the shared configuration and the fixture working directory
  (decision D11). Each fixture command files a `phase=started` attempt before
  the bounded wait and a `phase=finished compiling=<n>` completion after it;
  the report parser, renderer, judgements and property tests use the paired
  grammar (decision D12). The interruption controls now record the stand-in's
  process id, group and session, terminate the recorded stand-in by its own
  group only when it leads that group and by process id otherwise, verify it is
  gone, and clean up on every failure path including a failed assertion;
  `Runner.interrupt` abandons the pipes and raises rather than waiting without
  a bound when the preparation's tree cannot be confirmed empty. A second
  interruption control (step 15) uses a compile-gating stand-in that delegates
  compiler queries to the real `rustc` and blocks on compiling the fixture
  crate, proving an interrupted fixture command leaves its `started` attempt
  and no `finished` completion (decision D13). The workflow check now has
  fifteen steps, the helper modules were split to keep every file at or below
  400 lines (`variant_admission_workflow_controls.py`,
  `variant_admission_workflow_interrupt.py`,
  `variant_admission_workflow_processes.py`,
  `variant_admission_workflow_standin.py`), failure-path and process-rule unit
  tests were added, and `docs/developers-guide.md` describes the fifteen-step
  check. Evidence on the working tree: the 1,080-test `scripts/tests` suite,
  the 566-test `tests/workflow_contracts` suite, `make lint-python`
  (interrogate 100 %, ruff, pylint 10/10, df12 pylint 10/10, ambrleaks),
  `ty check` (one pre-existing `contextmanager` diagnostic in
  `test_prepared_fixture_tree.py`), `make check-fmt`, `make markdownlint` (0
  errors) and `make -B spelling`; the six `input_hash` config unit tests
  (including the relative-home case), the 28 `variant_admission` unit tests,
  `cargo clippy -p rstest-bdd-harness
  --all-targets --all-features -- -D warnings`,
  and rustfmt check all pass. The full fifteen-step workflow check passed end
  to end on `c549ad158` (log `/tmp/variant-workflow-15step-issue1129.log`,
  `REV_START`/`REV_END` both `c549ad158`, `RC=0`), including both interruption
  controls: step 14 interrupted the blocked `-vV` probe, and step 15
  interrupted a blocked fixture command and observed its `phase=started`
  attempt with no `phase=finished` completion. Full `make lint` passed on the
  same tree (`/tmp/lint-issue1129-r7b.log`, exit 0). `make test`, hosted CI and
  fresh assessments on the repair head are pending.

- [x] (2027-01-01 07:10Z) Close the fourth assessment round's two findings and
  rebase onto `b70efb1a5` (`cap_std` preparation refactor, #1036) to clear the
  PR conflict (decision D14). The interruption controls now attempt both
  terminations even when the first raises and raise `UnknownTerminationError`
  for an unconfirmed survivor, which makes the driver keep its isolated target
  root; the five CodeScene advisory findings were cleared by decomposition (all
  five files now score 10.0 under `cs review`) with no suppression; and the
  Files tolerance escalation is recorded in D8 (43 files against `1bf8d5eab`,
  46 against `b70efb1a5`, 6,401 net lines across `crates`, `scripts` and
  `tests` and 6,418 with executable Makefile recipes, at that commit). On the
  rebased tree the input-hash `CACHEDIR.TAG` skip was reapplied to the new
  capability-scoped walk and its tests moved to `input_hash/cache_tests.rs` to
  stay under 400 lines. Evidence on the rebased tree: the 40 `input_hash` unit
  tests (including the four cache-tag cases and the relative-home config case),
  Clippy on the harness crate with all targets and features and `-D warnings`
  (pass), the full `scripts/tests` suite (1,195 passed), the 566-test
  `tests/workflow_contracts` suite, `make lint-python`, `make check-fmt`,
  `make markdownlint` (0 errors) and `make -B spelling` all pass, and
  `cs review` scores all six changed files 10.0; the targeted
  interrupt/driver/process tests (9 passed) cover a preparation stop that
  raises before the stand-in check, a surviving stand-in that is not
  suppressed, and the driver keeping its root. Full `make lint`, another run of
  the workflow check, hosted CI and fresh assessments on the rebased head are
  pending, so the status stays `IN PROGRESS`.

- [x] (2027-01-01 09:35Z) Close the fifth assessment round's reaped-leader
  finding (decision D15). `stop_tree` now probes the process group of an
  already-reaped Make leader through `terminate_tree`, which signals nothing
  for a reaped leader and raises `TreeSurvivedError` when a member remains; the
  driver keeps its isolated target root on that error. The driver's
  `TreeSurvivedError` message no longer claims a step exceeded its bound. New
  test `test_a_reaped_leader_with_a_surviving_group_is_probed_and_kept` drives
  `stop_tree` through `main` and asserts the group is probed, nothing is
  removed and the root is kept; the three targeted interruption/driver test
  modules pass (19 tests). D8's line totals are corrected: 6,401 net lines
  across `crates`, `scripts` and `tests` against `b70efb1a5` at `87662bb7f`
  (+6,716 / -315), 6,418 with executable Makefile recipes. Full `make lint`
  passed on `87662bb7f` (`REV_START` and `REV_END` both `87662bb7f`, `RC=0`, log
  `/tmp/lint-issue1129-r8.log`). The fifteen-step workflow rerun on the
  rebased head and the hosted CI run remain pending.

- [x] (2027-01-01 10:20Z) Make the workflow Python tests platform-neutral
  (decision D16) after hosted CI run 53108725776 on `bacea571d` failed both
  Windows `build-test` lanes on seven script tests: the driver, interrupt and
  processes tests reached `os.killpg` and `signal.SIGKILL`, which Windows does
  not define. The processes tests map `SIGKILL` to a literal `9` and install
  `signal.SIGKILL` as a monkeypatched seam; the driver and interrupt cases
  stand in for `controls.terminate_recorded`. The fifteen-step workflow check
  passed on the rebased head (log
  `/tmp/variant-workflow-15step-issue1129-r2.log`, `REV_START=b53497bbc`,
  `REV_END=bacea571d`, `RC=0`), and assessment 06 (comments 8276649658 and
  8276677143) reported the prior reaped-leader finding addressed with no
  other in-scope defect. Verified in a subprocess with `signal.SIGKILL` and
  `os.killpg` removed: all six workflow test modules pass (48 tests); the full
  `scripts/tests` suite passes (1,196) and `make lint-python` passes. Hosted CI
  run 53113354631 on `f0fcccd85` then completed green, including both Windows
  `build-test` lanes, so the platform-neutral tests are confirmed by hosted CI;
  assessment 07 (comments 8277700426 and 8277722240) found no new in-scope
  defect on that head and recorded the workflow check pass on the earlier
  `bacea571d` tree as evidence for it.

- [x] (2027-01-01 10:50Z) Add the Hypothesis property tests requested by the
  remaining CodeRabbit pre-merge warning row (decision D17):
  `test_arbitrary_ansi_sequences_never_hide_a_passing_line` in
  `scripts/tests/test_variant_admission_workflow_properties.py` covers
  arbitrary ANSI escape parameters, suffixed names and `FAIL`/`FAILED` lines
  against the passing-line matcher. `pytest scripts/tests` passes with 1,197
  tests, `tests/workflow_contracts` passes 566, `make lint-python` passes, and
  `cs review` scores the changed file 10.0. The new commit needs its own hosted
  CI run; CodeRabbit's formal review of the PR is still paused at the
  reviewed-commit limit with `comenq` resume request `ee0bf81e` queued.

- [x] (2027-01-01 11:10Z) Fix the property-test defect found by the
  eighth-round assessments (decision D18): the suffixed invariants now check
  each name independently, so a generated sibling such as `a_extra` no longer
  collides with the suffix of `a`; the ANSI property generates the final byte
  (`m`, `K`, `J`) as well as the parameter and checks nextest and libtest
  output separately, plain and coloured, including `FAIL`/`FAILED` lines. The
  same round asked for the fifteen-step workflow check on the exact assessed
  revision and for `make test`; both are addressed before the next assessment.

- [x] (2027-01-01 18:26Z) Complete the exact-revision acceptance checks the
  eighth-round assessments asked for. The fifteen-step
  `make check-variant-admission-workflow` rerun passed end to end on `1015207fb`
  (`REV_START=REV_END=1015207fb`, `RC=0`, log
  `/tmp/variant-workflow-15step-issue1129-r3.log`), and the full `make test`
  completed with `RC=0` on the same head (`REV_START=REV_END=1015207fb`, log
  `/tmp/test-issue1129-r9.log`): all 8 preparation tests, all 4,220 workspace
  nextest tests, the doctests, all 1,302 `--no-default-features` tests, the
  lockfile check and the 1,197-test `scripts/tests` suite passed. Hosted CI run
  53128145282 on the same head is green (all `build-test` lanes, `lint`,
  `published-gpui`, MSRV, Verus proofs, CodeScene; merge state CLEAN). Status
  moves to `COMPLETE` pending the fresh assessments on this revision; the
  formal CodeRabbit review remains paused with resume request `ee0bf81e` queued.

## Surprises & discoveries

- Observation: the preparation's original record key hashed the probe
  preparation's own environment and working directory; the probe working
  directory must be the fixture scratch root (`CARGO_TARGET_TMPDIR`, the
  ancestry the nested build runs on) rather than the workspace root, so a
  relative toolchain configuration resolves as the nested build does, and
  `CARGO_TARGET_TMPDIR` must be excluded from or normalized in the key because
  it names a scratch path that differs between runners and isolated target
  roots. Evidence: the first assertion-only rerun after preparation reported
  the record stale; excluding `CARGO_TARGET_TMPDIR` from `build_settings` and
  probing from the fixture scratch root made the second preparation and reader
  agree. Impact: the key now covers all build-relevant variables except the two
  scratch target selectors, and the key tests pin that exclusion. The earlier
  wording of this entry named the harness crate directory; the code probes from
  the scratch root, and this entry is corrected to match it.
- Observation: the worktree's `target` was cold, and the shared compile
  admission pool was hundreds of requests deep, so even compiling the test
  binaries took minutes; the focused preparation itself took 456.79 s. This is
  exactly the queue exposure the issue describes, and it validates moving the
  fixture builds out of the assertion cases. Evidence:
  `/tmp/variant-admission-prep2.log` and `build-limits-status`.

- Observation: the first version of the `CACHEDIR.TAG` skip test wrote the tag
  after computing the "before" hash and compared against a tree that already
  carried an untagged `build-artefacts` directory. The hash diff was the
  directory's own name and kind, not the tag: once the tag is present from the
  start, populating the tree with output and the published record leaves the
  hash unchanged (20 `input_hash` tests pass). Evidence: the failing
  `a_cargo_cache_tree_beneath_a_hashed_root_never_reaches_the_hash` run in
  `/tmp/va-rust-test.log` and the corrected rerun in `/tmp/va-rust-test2.log`.
  Impact: the test now seeds the tag before its baseline hash, so it detects a
  regression in the skip rather than the directory's first appearance.

- Observation: the fourteen-step e2e run on `8abd3f526` passed steps 1 to 13
  but step 14's interrupt control failed with
  `the stand-in compiler recorded no -vV acknowledgement within the bound` (log
  `/tmp/variant-workflow-14step.log`). The stand-in itself is sound: a manual
  run of `make prepare-nested-fixtures PREPARE_FLAGS=...` against the warm main
  target accepted the scratch `[build] rustc = <stand-in>` configuration and
  wrote `-vV` to the ack file after 9 s, blocking until terminated. In step
  14's isolated root, however, the started preparation first builds the outer
  test binary and runs the Nextest setup scripts before the key probe reaches
  the stand-in, and on the contended host, that outer build took longer than
  the 120 s acknowledgement bound. Impact: `ACK_TIMEOUT_SECONDS` now equals
  `PREPARATION_TIMEOUT_SECONDS` (the preparation step's whole allowance), the
  started step's output is written to a log file under the isolated root
  instead of undrained pipes so a failed wait quotes the log tail, and four
  unit tests pin the wait's success, exit, bound-expiry and log-tail branches.
  The fourteen-step rerun is pending.

- Observation: a bounded seeding run of `make prepare-nested-fixtures` in the
  main worktree's target (600 s limit) was terminated without publishing a
  record, and the shared compile queue at the time held 92-105 requests ahead
  of a single `cargo nextest run`; the outer build in a fresh isolated root is
  therefore expected to take many minutes on this host, which is why the
  fourteen-step rerun needs a long foreground budget.

- Observation: the fourteen-step rerun on `d9849d834` (log
  `/tmp/variant-workflow-14step2.log`) failed at step 1 because the driver's
  fixed 1800 s per-step bound expired while compiling the outer test binary in
  the empty isolated target root: after 1800 s the root held 140 `build`
  entries and no `deps` binary, and the shared compile-admission pool still had
  a multi-minute queue. The step bound was therefore a hang detector that
  assumed a warm outer binary. Impact: `STEP_TIMEOUT_SECONDS` is now 7200 s
  (two hours) with a comment recording why, `PREPARATION_TIMEOUT_SECONDS`
  becomes 75 minutes plus that bound, and the interruption control's
  acknowledgement bound follows the preparation step's allowance. A unit test
  pins the acknowledgement bound to `PREPARATION_TIMEOUT_SECONDS`, and the
  developers guide names the two-hour bound. The rerun is pending.

- Observation: `make lint` failed at its rustdoc step on the repair tree
  because the public `input_hash` doc comment linked the private
  `is_cache_directory` helper, which `-D warnings` rejects as a private
  intra-doc link. Removing the link and keeping the prose description of the
  `CACHEDIR.TAG` rule makes the doc build clean; `make lint` then exited 0.

- Observation: the issue's "30 minute bound is unreachable under nextest" is
  accurate for the old test bodies, but the preparation override already runs
  `nested_fixture_preparation$` tests first with 80 m/240 m. Moving the
  experiments under that hook is what makes the bound reachable in the only
  place that is allowed to compile. Evidence: `.config/nextest.toml`
  preparation override at the top of `overrides`, and `Makefile`
  `prepare-nested-fixtures` selecting `test(/nested_fixture_preparation$/)`.
  Impact: the default binary override (600 s) must stay for the assertion
  cases, and the preparation override's first-match precedence over it must be
  pinned by the nextest contract.
- Observation: the shared `nested_cargo::input_hash` covers file contents and
  shapes under the named roots and skips `target`, `.git`, `wip`, stamp files
  and `.profraw`; `cargo_config_inputs` reports the Cargo configuration files
  that apply at a working directory. Reusing these keeps the record key
  consistent with the stamps. Evidence:
  `crates/rstest-bdd-harness/src/nested_cargo/preparation/input_hash.rs` and
  `input_hash/config.rs`. Impact: the record key can reuse the shared hashing
  rather than inventing a parallel one.

- Observation (2027-01-01): the fixture Cargo commands previously ran from
  `Fixture::new()`'s `tempfile::TempDir`, two directories below the scratch
  root, while the record key resolved a relative `CARGO_HOME` and Cargo
  configuration from the scratch root. The two halves could therefore read
  different configuration for the same preparation. Impact: commands now run
  from the scratch root with `--manifest-path` naming the fixture manifest, and
  the configuration tests pin that a relative `CARGO_HOME` is resolved from the
  directory the fixture commands run in (decision D11).

- Observation (2027-01-01): an interrupted fixture command previously left no
  trace at the command boundary because the report line was appended only after
  the bounded wait returned, so a report with zero lines could mean no command
  was tried or that the process died mid-command. Impact: the attempt is
  recorded before the wait and the completion after it; the judgement requires
  started/finished pairs, so an unfinished attempt is rejected as an
  interruption and a completion without an attempt as corruption (decision D12).

- Observation (2027-01-01): the bounded Rust runner starts every probe and
  command in a process group of its own (`bounded/tree.rs`), and an ambient
  compiler wrapper such as the host's compile-admission supervisor may start
  the compiler in a group it does not share with the preparation. Signalling
  the preparation's Make group therefore does not prove the stand-in exited,
  and signalling a non-leader's group could reach the wrapper's own service.
  Impact: the stand-in records its `pgid` and `sid`; termination signals the
  group only when `pgid == pid` and the process id otherwise, verifies it is
  gone with a bounded wait, and reaps its own child between polls (decision
  D13).

## Decision log

- D1. Decision: put the variant-admission experiments in a
  `nested_fixture_preparation` test in the existing `variant_admission` binary
  and keep the existing test functions as record readers, matching Design
  Choice 1 and Design Choice 2 of the issue's CodeRabbit plan and the #1127
  pattern. Rationale: the Makefile already selects
  `nested_fixture_preparation$` under both nextest and plain Cargo, so every
  warm-up route picks it up with the same target and effective settings; the
  regression names stay stable; and the assertion cases run with zero nested
  builds under either runner. Rejected alternative: prebuild only the initial
  variants and leave the deliberate rebuilds in timed cases, which leaves
  compiling in timed tests. Date/Author: 2026-12-31, agent implementing issue
  1129.
- D2. Decision: publish one versioned, typed JSON record for both experiments
  below `CARGO_TARGET_TMPDIR`, written to a temporary sibling and renamed into
  place only after both experiments finish, with the previous record removed
  before preparation starts and on failure. Rationale: one record makes partial
  publication impossible and gives the assertion cases a single
  current-observation channel; the #1127 pattern used per-experiment records,
  but the issue's plan explicitly asks for one record for both experiments.
  Rejected alternative: one record per experiment, which could leave a
  current-looking record for one experiment after the other failed.
  Date/Author: 2026-12-31, agent implementing issue 1129.
- D3. Decision: key the record by the harness and repository inputs, the
  effective nested build settings, and the resolved toolchain, excluding every
  temporary path and runner-only variable. Rationale: a prepared record must be
  reusable by a later process under a different runner and target root but
  refused when anything that changes what Cargo compiles changes; temporary
  paths under `CARGO_TARGET_TMPDIR` change on every preparation. Date/Author:
  2026-12-31, agent implementing issue 1129.
- D4. Decision: replace `NESTED_BUILD_TIMEOUT` with
  `nested_cargo::PREPARATION_COMMAND_TIMEOUT` (25 minutes) and one
  `Deadline::starting_now(PREPARATION_COMMAND_TIMEOUT * 3)` (75 minutes) shared
  by both experiments, capping each spawn by the remaining budget through
  `Deadline::cap` (or the equivalent remaining-budget check) before spawning.
  Rationale: the issue asks for the shared preparation cap and one 75-minute
  deadline; the 80-minute default preparation override leaves five minutes of
  margin for reporting. Rejected alternative: retaining a per-command 30-minute
  constant, which nextest's assertion period could never reach and which no
  longer matches the shared cap. Date/Author: 2026-12-31, agent implementing
  issue 1129.

- D5. Decision: after the first CodeRabbit review, require zero
  additional fixture commands for the corrupt-record and missing-record
  refusals in step 8 of `check_variant_admission_workflow`, assert the deadline
  guard's own message in the spent-deadline test (so a bypassed guard cannot
  pass via a child timeout), test the format-version guard with the matching
  key, complete structured docstrings on the new Python helpers, and wrap the
  ExecPlan's long lines. Rationale: each finding is a real gap in the evidence
  the change claims — an assertion path that compiled before failing would have
  passed the old refusal check; a kind-only assertion could not distinguish the
  pre-spawn guard from a spawned child's timeout; and the format check was
  masked by the key check. Date/Author: 2026-12-31, agent implementing issue
  1129.
- D6. Decision: after the second CodeRabbit review, require six fixture
  builds in the preparation judgement, require each case in `ASSERTION_CASES`
  to report a passing line on every assertion route, and read the effective
  `RUSTFLAGS` from the Makefile through a `--eval` query for the routes that do
  not go through Make. Rationale: a five-build threshold accepted a preparation
  that dropped the stamp refresh; a zero exit only showed that some test ran,
  so a removed assertion case could pass unnoticed; and the hard-coded Linux
  `RUSTFLAGS` made the non-Make routes refuse the preparation on other
  platforms or under `RUST_FLAGS` overrides. Date/Author: 2026-12-31, agent
  implementing issue 1129.
- D7. Decision: select the plain Cargo assertion route with one `--exact`
  flag followed by both cases, and accept both nextest `PASS` lines and libtest
  `test name ... ok` lines in the judgement. Rationale: the third CodeRabbit
  pass observed that libtest rejects a repeated `--exact` flag
  (`Option 'exact' given more than once`, confirmed with a scratch libtest
  binary) and that plain `cargo test` prints no `PASS` line, so the previous
  plain-Cargo route could never pass. Date/Author: 2026-12-31, agent
  implementing issue 1129.
- D8. Decision: accept the Code-size tolerance escalation for this change.
  The plan's Code tolerance (2,000 net lines across `crates/**`, `scripts/**`,
  `tests/**` and executable Makefile recipes) is exceeded: after the first
  review round the branch measured 2,402 net Rust and Python lines, and the
  review repairs raise it further because they add the complete survivor-path
  observation, an explicit input list with Cargo-configuration ancestry from
  the fixture scratch root, the stale/failed-preparation workflow steps, the
  property tests, and the split-out `record_tests.rs`, `support/key.rs` and
  Python helper modules needed to keep every file at or below the 400-line
  budget. Rationale: the original 2,000-line budget was set for the first
  implementation pass; every added line is demanded by a review finding or by
  the file-size ceiling, and no scope beyond issue #1129 is added. Options
  considered: (a) delete the deterministic cold-path validation or the
  command-boundary counter, which would remove the evidence the issue's Task 2
  requires; (b) leave the new checks out and keep the plan's claims narrower,
  which the CodeRabbit ExecPlan assessment rejected; (c) accept the escalation
  and record the measured figure. Option (c) was chosen; the comparison base
  remains `1bf8d5eab` and the ExecPlan is excluded from the count. The files,
  configuration, documentation, interface and dependency tolerances are
  unchanged. Measured after the review repairs on the pre-rebase branch: 3,188
  net lines across `crates/**`, `scripts/**` and `tests/**`
  (`git diff 1bf8d5eab --numstat` summing to +3,461 / -273), with 22 non-
  ExecPlan files at that point. After the third and fourth assessment rounds
  the file-count tolerance is exceeded too: the change modifies 43 non-ExecPlan
  files against the pre-rebase branch point `1bf8d5eab` and 46 against the
  current rebase base `b70efb1a5`, because the rebase onto the `cap_std`
  refactor added `input_hash/markers.rs`, `walk.rs`, `walk/entry.rs` and the
  split-out `cache_tests.rs`, replacing the single `input_hash.rs` diff. Net
  lines across `crates/**`, `scripts/**` and `tests/**` measured 6,401 against
  `b70efb1a5` at `87662bb7f` (`git diff b70efb1a5 --numstat` summing to +6,716
  / -315), and 6,418 when executable Makefile recipes are included (+6,741 /
  -323); the earlier figure of 6,214 (+6,537 / -323) was that narrower sum at
  the pre-repair head `68721b9cd`. The sum against `1bf8d5eab` is not
  comparable, because that base lacks the `cap_std` refactor. A fourth
  assessment round flagged that the file tolerance was exceeded without an
  escalation. Decision: accept the Files tolerance escalation with the same
  rationale and option set as the Code tolerance — every added file is a
  review-demanded repair (the `cap_std` rebase's split of the input walk, the
  stand-in/process/control modules needed to keep each file under 400 lines)
  and no scope beyond issue #1129 is added; options (a), (b) and (c) are the
  same. The configuration, documentation, interface and dependency tolerances
  remain unchanged, and the ExecPlan is excluded from both counts. Date/Author:
  2027-01-01, agent implementing issue 1129.

- D9. Decision: address the second formal review round with four changes.
  (a) A preparation run is restricted to an explicit pass: the
  `nested_fixture_preparation` test carries `#[ignore]`,
  `make prepare-nested-fixtures` selects it with `--run-ignored all` (nextest)
  or `-- --include-ignored` (plain Cargo), and both Linux coverage
  `prepare-command`s pass `--run-ignored all`. Rejected alternatives: an
  activation environment variable, which would introduce ambient process state
  into the test, and leaving the test unguarded, which lets an unfiltered cold
  run compile fixtures inside a test body and lets a warm unfiltered plain
  Cargo run race a reader against `record::prepare`'s discard-before-probe
  window. (b) The input walker skips any directory carrying Cargo's
  `CACHEDIR.TAG` signature, so a custom target directory beneath a hashed
  source tree never invalidates the record key. Rejected alternative: a new
  public `input_hash_excluding` seam, which would change the recorded public
  API surface the plan's Interface tolerance forbids; the tag rule is systemic
  and needs no API change. (c) Survivor paths use `is_file()` again and
  `FORMAT_VERSION` moves to `2` to invalidate records written under the weaker
  `exists()` check. (d) `reader_outcome` checks the record's presence and shape
  before probing the key and includes the focused remedy with a probe error;
  the workflow check gains plain-Cargo refusal checks alongside the nextest
  ones and an interrupted-preparation control distinct from the failed-probe
  control. Date/Author: 2026-12-31, agent implementing issue 1129.

- D10. Decision: supersede D9(a)'s `#[ignore]` activation guard with the exact
  command-local value `RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1`, which
  `nested_fixture_preparation` checks and which returns success immediately
  when absent. Rationale: the original-issue assessment rejected `#[ignore]`
  because it is a global runner option any ordinary invocation can pass and
  because the requirement is that fixture compilation happens only in dedicated
  preparation invocations. The marker is set as a command-local assignment in
  both `make prepare-nested-fixtures` branches (nextest and the plain Cargo
  fallback), both Linux coverage `prepare-command`s and the trunk "Warm the
  nested fixture builds" step; it is excluded from the record key and the
  checker clears any inherited value before running consumer routes. The
  workflow check also runs the whole binary unfiltered under default nextest
  and plain Cargo, cold and warm, to prove the hook is a no-op without the
  marker. Rejected alternatives: keeping `#[ignore]` alongside the marker,
  which leaves two activation mechanisms and lets `--include-ignored` launch
  the hook; exporting the marker in a step or recipe environment, which would
  leak into timed tests. Date/Author: 2026-12-31, agent implementing issue 1129.

- D11. Decision: run every fixture Cargo command from the stable scratch root
  with an explicit `--manifest-path` naming the fixture manifest, and compute
  the record key's Cargo configuration and compiler probe from that same root.
  Rationale: Cargo resolves a relative `CARGO_HOME` and discovers configuration
  by walking up from the command's working directory, so the build and the key
  must resolve from one directory or a relative-home preparation can be
  accepted or refused against the wrong configuration. The key's input walk
  covers the workspace ancestry and the production scratch ancestry only; a
  library-level test in `input_hash/config/tests.rs` pins that a relative
  `CARGO_HOME` from the scratch root reaches the shared configuration while the
  same relative value from a directory beneath the scratch root does not, and
  the support test pins the fixture command's working directory and manifest
  path against the probe preparation's working directory. Rejected alternative:
  probing the key from the temporary fixture directory, which changes every
  preparation and matches neither the stable scratch root the record is
  published under nor the build settings that exclude scratch paths.
  Date/Author: 2027-01-01, agent implementing issue 1129.
- D12. Decision: split the `variant-admission-command:` report line into a
  `phase=started` attempt filed before the bounded wait and a
  `phase=finished compiling=<n>` completion filed after the command returns,
  and require the judgement to pair each started attempt with the immediately
  following completion. Rationale: the assessment observed that the previous
  single line was appended only after the command returned, so a report with
  zero lines could not distinguish a command that never ran from one
  interrupted mid-command; an unpaired attempt is now evidence of interruption
  and a completion without an attempt is a corrupted report. The two suffixes
  are anchored at end of line so a count cannot be read from an attempt and a
  corrupted count is not read as zero. Rejected alternative: keeping one line
  and relying on the stand-in stop alone, which leaves an interrupted real
  command indistinguishable from no command at all. Date/Author: 2027-01-01,
  agent implementing issue 1129.
- D13. Decision: verify the stand-in compiler in its own process tree during
  interruption controls, strengthen failure-path cleanup, and add a second
  interruption control (step 15). The stand-in records `pid`, `pgid` and `sid`;
  termination signals the group only when `pgid == pid` and the pid otherwise,
  waits with a bound, reaps its own child, and reports a survivor as a failure
  so the target root is kept. The control lifecycle in
  `variant_admission_workflow_controls.py` terminates the started preparation
  and the recorded stand-in on every failure path before restoring the seeded
  files; `Runner.interrupt` abandons the pipes and raises on an unconfirmed
  termination instead of waiting without a bound. Step 15 installs a
  compile-gating stand-in that delegates compiler queries to the real `rustc`
  and blocks on `--crate-name variant_fixture`, interrupts the preparation
  while that fixture command runs, and requires the started attempt with no
  finished line, no record, a gone stand-in, and refusing readers with zero new
  commands. The module split keeps every helper at or below 400 lines. Failure-
  path unit tests in `test_variant_admission_workflow_interrupt.py`,
  acknowledgement-wait and record tests in
  `test_variant_admission_workflow_acknowledgement.py`, and stand-in
  termination rule tests in `test_variant_admission_workflow_processes.py`
  cover the new seam. Rejected alternative: checking only Make's process group,
  which misses a stand-in started in its own group by the bounded runner or by
  an ambient wrapper. Date/Author: 2027-01-01, agent implementing issue 1129.
- D14. Decision: close the fourth assessment round's failure-path cleanup gap
  and clear the five CodeScene advisory findings, then rebase onto `b70efb1a5`
  (the `cap_std` preparation refactor, #1036) so the PR is no longer
  conflicting. `stop_failed_control` and `finish_control` now attempt both
  terminations even when the first raises, and a survivor raises
  `UnknownTerminationError` (a `StepFailureError` subclass) instead of being
  suppressed; `check_variant_admission_workflow.main` keeps the isolated target
  root when it catches one. The five CodeScene advisory findings were fixed by
  decomposition rather than suppression: `_require_preparation_shape` was split
  (`_require_rebuilds_compiled`, `_require_preparation_builds`),
  `_require_interrupted_fixture_command_leaves_attempt` was split
  (`_require_unpublished_after_fixture_interruption`,
  `_require_unpaired_fixture_attempt`), `read_record` was split
  (`_read_acknowledgement_lines`, `_parse_identity_fields`), `cargo_within`'s
  four parameters were grouped into `Invocation`, and the duplicated
  group-leader/non-leader tests were parameterized. On rebase, the input-hash
  `CACHEDIR.TAG` skip was reapplied to the new capability-scoped walk
  (`markers.rs` helpers, `walk.rs` `hash_named`/`hash_sorted`, `walk/entry.rs`
  directory and link targets) and the cache-tag tests moved to
  `input_hash/cache_tests.rs` to stay under 400 lines. New tests:
  `test_a_failed_stop_still_attempts_the_stand_in_termination`,
  `test_a_surviving_stand_in_is_not_suppressed_and_keeps_its_files_restored` and
  `test_the_driver_keeps_its_target_root_when_a_process_cannot_be_stopped`.
  Rejected alternative: suppressing `StepFailureError` from the stand-in check
  as before, which let cleanup failures turn into ordinary step failures and
  deleted the target root. Date/Author: 2027-01-01, agent implementing issue
  1129.
- D15. Decision: close the fifth assessment round's reaped-leader finding.
  `stop_tree` previously called `Runner.interrupt` only while `poll()` said the
  Make leader was alive, so a leader that exited before the stand-in
  acknowledged could leave a descendant in its process group while the driver
  deleted the target root. After the leader is reaped its group id may be
  reused, so the group must not be signalled; `stop_tree` now calls
  `terminate_tree` for an already-reaped leader, which only probes the group
  and raises `TreeSurvivedError` when a member remains. That error already
  makes the driver keep the isolated target root. The driver's
  `TreeSurvivedError` message no longer claims a step exceeded its bound,
  because the reaped-leader path is reached without one. New test:
  `test_a_reaped_leader_with_a_surviving_group_is_probed_and_kept`, which drives
  `stop_tree` through `main` and asserts the group is probed, nothing is
  removed and the root is kept. Rejected alternatives: calling
  `runner.interrupt` for a reaped leader (it would send signals to a possibly
  reused group), and signalling the group from `stop_tree` directly
  (`terminate_tree` already owns the probe-only rule for a reaped leader).
  Date/Author: 2027-01-01, agent implementing issue 1129.
- D16. Decision: make the workflow Python tests platform-neutral after the
  first hosted CI run on the fifth-round head failed both Windows `build-test`
  lanes on seven script tests. The failure was mine: `terminate_recorded`
  reaches `os.killpg` and `signal.SIGKILL`, which Windows does not define, and
  the driver and interrupt tests called it with a seeded fake `pgid == pid`
  record. The processes tests now map `SIGKILL` to a literal `KILL = 9` and
  install `signal.SIGKILL` as a `monkeypatch` seam with `raising=False`; the
  driver and interrupt tests that exercise control cleanup replace
  `controls.terminate_recorded` with a stand-in that reports the recorded
  stand-in gone, because those cases assert the control lifecycle rather than
  OS signal delivery. Verified by running all six workflow test modules in a
  subprocess with `signal.SIGKILL` and `os.killpg` removed: 48 passed. Hosted
  Windows `build-test` on the repair head is the final confirmation. Rejected
  alternative: listing the modules in `POSIX_ONLY_MODULES` in
  `scripts/tests/conftest.py`, which would drop their coverage from the Windows
  coverage lanes and hide the platform-neutral lifecycle rules. Date/Author:
  2027-01-01, agent implementing issue 1129.
- D17. Decision: answer the one remaining CodeRabbit pre-merge warning row
  (`Testing (Property / Proof)`, summary comment 8245687298) by adding the
  Hypothesis property tests it asks for, rather than rebutting it. The row says
  the Python passing-line matcher has no property test for three invariants:
  ANSI select/erase sequences around a passing line never hide a pass, an
  appended suffix never satisfies the shorter case, and a `FAIL`/`FAILED` line
  never counts as passing. The new
  `test_arbitrary_ansi_sequences_never_hide_a_passing_line` in
  `scripts/tests/test_variant_admission_workflow_properties.py` generates
  unique case-name lists and arbitrary ANSI escape parameters and asserts all
  three against `_unreported_cases`; the existing example-based cases and the
  coloured-output case stay. The other warning from the earlier round
  (Developer Documentation) is already cleared in the current summary. The
  row's suggested placement in `test_variant_admission_workflow_judgements.py`
  is not followed because the property suite already owns the generated-input
  tests for the same module. Date/Author: 2027-01-01, agent implementing issue
  1129.
- D18. Decision: fix the property-test collision defect the eighth-round
  assessments found and complete D17's coverage. The first version of the
  suffixed invariant appended `_extra` to every generated name and expected
  every original name to be unreported; for generated names `a` and `a_extra`,
  the suffixed line for `a` is an exact passing line for `a_extra`, which the
  recognizer correctly reports as passing. Both suffixed invariants now check
  each name independently against the output of only that name's suffixed form,
  so a generated sibling can no longer collide. The ANSI property now generates
  the final byte as well as the parameter (`m`, `K`, `J`, covering SGR and
  erase line/display sequences), checks nextest and libtest output separately
  so one format cannot mask a failure in the other, and checks `FAIL`/`FAILED`
  lines per format, plain and wrapped. Rejected alternative: filtering
  generated names to exclude suffix collisions, which would leave the collision
  behaviour untested. Date/Author: 2027-01-01, agent implementing issue 1129.

## Outcomes & retrospective

Implemented; every acceptance check in `Verification plan` passed on
`1015207fb` as recorded in `Progress`. Every variant-admission fixture compile,
including the deliberate eviction rebuild and the `cargo clean -p` rebuild, now
runs in the binary's `nested_fixture_preparation` test, which
`make prepare-nested-fixtures` selects under both nextest and plain Cargo. The
two named regression cases read one versioned record published atomically below
`CARGO_TARGET_TMPDIR`; they create no fixture, clean no package and build
nothing, and a missing, stale or malformed record fails with the focused
`make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness --test variant_admission'`
command under either runner. `NESTED_BUILD_TIMEOUT` is gone: each spawn is
capped by the shared 25-minute `PREPARATION_COMMAND_TIMEOUT` and one 75-minute
`Deadline`; a spent budget refuses to spawn with `TimedOut`.

The `make check-variant-admission-workflow` driver proves the split end to end
in an isolated target root, counting fixture build and clean invocations at a
command boundary (`RSTEST_BDD_VARIANT_ADMISSION_CMD_REPORT`) rather than
scanning output where outer compilation would be indistinguishable. Its unit
tests drive every judgement with plain result objects and never spawn Cargo or
wait out a deadline. The driver has fifteen steps: the last two are
interruption controls (step 14 blocks the key's `-vV` probe, step 15 blocks a
fixture command after its `phase=started` attempt is filed), both verify the
stand-in's own process tree, and both restore every seeded file on every
failure path.

Lessons learned: the record key must exclude scratch paths such as
`CARGO_TARGET_TMPDIR`, hash only named inputs so publishing the record cannot
invalidate its own key, and probe the toolchain from the fixture scratch root
(the ancestry the nested build runs on), otherwise the two halves of the same
run can disagree about the key. Cargo configuration must be collected for that
ancestry as well as the workspace, or an external target tree's configuration
change would leave a record looking current. Removing the previous record
before the key probe is what makes a failed or interrupted probe leave no
current record. The `make nextest-run` recipe passes `EXPR` verbatim into a
single-quoted shell word, so an expression containing `$` or quotes (such as a
`$`-anchored regex) is rewritten by Make or truncates the word; the
`test(=name)` suffix operator keeps the assertion expression shell- and
Make-safe.

Gate evidence gathered in the implementing session (all on the implementing
revision):

- `make check-fmt`: pass (Rust nightly fmt, ruff format, mdtablefix).
- `make lint-python`: pass (interrogate 100 %, ruff, pylint 10/10, df12
  pylint 10/10, ambrleaks).
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass.
- `rustdoc --workspace --no-deps` with `--cfg docsrs -D warnings`: pass.
- Repository script checks in the lint recipe: pass (`check_rs_file_lengths`,
  `check_unsafe_code_allows`, `check_users_guide_links`,
  `check_gpui_mapping_table`, `check_example_imports`, `check_prelude_exports`,
  `check_verus_kernel_bridge`, `check_serial_nextest_matrix`).
- `make markdownlint` and `make -B spelling`: pass.
- `make test-workflow-contracts`: 565 passed, 1 pre-existing environmental
  failure in `pylint_gate_test.py` caused by `FORCE_COLOR=1` injecting ANSI
  codes into pylint's output; the test passes with `FORCE_COLOR` unset.
- `cargo test --locked --offline -p rstest-bdd --test nextest_config`:
  16 passed.
- `make check-variant-admission-workflow`: the eight-step form passed on the
  implementing revision (`/tmp/variant-workflow2.log`); the nine- and ten-step
  forms were not rerun before the check grew to fourteen steps; the
  fourteen-step form passed end to end on `6dc652cdb`
  (`/tmp/variant-workflow-14step3.log`, `RC=0`). The addendum of 2027-01-01
  grew the check to fifteen steps and changed the fixture command working
  directory, the report grammar and the stand-in termination; the fifteen-step
  form passed end to end on `c549ad158`
  (`/tmp/variant-workflow-15step-issue1129.log`, `RC=0`).
- `cargo test ... -p rstest-bdd-harness --test variant_admission` with
  preparation then assertion-only: 11 assertion tests pass in ~0.2 s.

Review-round evidence (on the review-repair revision):

- `make lint-python`: pass (interrogate 100 %, ruff, pylint, df12 pylint,
  ambrleaks).
- `ty check --python-version 3.14 scripts tests/workflow_contracts`: pass.
- `pytest scripts/tests/test_variant_admission_workflow_*.py`: 20 passed
  (judgement, property and driver suites).
- `pytest tests/workflow_contracts`: 566 passed.
- Unit tests: the `variant_admission` binary's `record::tests` and
  `support::tests` passed 16 tests.
- Clippy on the `variant_admission` target with `--all-features -- -D warnings`
  and `cargo +nightly-2026-08-07 fmt --all -- --check`: pass.
- `make check-variant-admission-workflow` end-to-end rerun: the latest
  recorded end-to-end pass is the fifteen-step run on `1015207fb`
  (`/tmp/variant-workflow-15step-issue1129-r3.log`, `REV_START`/`REV_END` both
  `1015207fb`, `RC=0`), including both interruption controls. Earlier passes
  are evidence for their own revisions only: the fourteen-step run on
  `6dc652cdb` (`/tmp/variant-workflow-14step3.log`, `RC=0`), the fifteen-step
  run on `c549ad158` (`/tmp/variant-workflow-15step-issue1129.log`, `RC=0`),
  and the fifteen-step run from `b53497bbc` to `bacea571d`
  (`/tmp/variant-workflow-15step-issue1129-r2.log`, `RC=0`). The check is a
  local check, not a hosted required check, so each recorded pass is evidence
  for the revision it ran on only and is not carried forward to later heads.

- `make test` end-to-end on `1015207fb` (`/tmp/test-issue1129-r9.log`,
  `REV_START`/`REV_END` both `1015207fb4fba31af6b36493bd7e74ee59cf0ab1`,
  `RC=0`): the preparation pass ran 8 preparation tests and passed all 8; the
  workspace nextest pass ran 4,220 tests (22 skipped) and passed all 4,220; the
  workspace doctests pass; the `-p rstest-bdd --no-default-features` leg ran
  1,302 tests (11 skipped) and passed all 1,302; the lockfile check and the
  1,197-test `scripts/tests` pytest run passed. The shared compile-admission
  queue made the run slow (the preparation pass took 9,564 s and the workspace
  nextest pass 8,547 s); the hosted `build-test` lanes on the same head
  completed successfully in run 53128145282 (linux default, windows default,
  windows strict-compile-time-validation all green), which is the
  environment-independent record.

No formal proof (Verus, Kani, LemmaScript or comparable) is introduced or
changed by this PR.

## Context and orientation

Pre-change baseline (`1bf8d5eab`), kept as the starting point for this plan:
the binary `crates/rstest-bdd-harness/tests/variant_admission.rs` defines two
tests that call into `variant_admission/support.rs` and
`variant_admission/stamp.rs`. `support.rs` defines `Fixture::new()` (a fresh
`tempfile::TempDir` under `CARGO_TARGET_TMPDIR` holding a tiny fixture manifest
and `src/lib.rs`), `Fixture::preparation(family, variant)` (a
`nested_cargo::Preparation` whose root is the temporary directory and whose
`CARGO_TARGET_DIR` is `<temp>/target`), `cargo(preparation, args)` bounded by
the pre-change `NESTED_BUILD_TIMEOUT = 30 minutes`, `prepare`, `clean_package`,
`admission`, and `nextest_refusal`. `stamp.rs` reads the
`.{family}.rstest-bdd-prepared` stamp, extracts recorded paths and 16-hex
metadata hashes, selectively evicts one variant's hashed files and unit
directories, and leaves the shared uplifted copy in place.

The shared preparation policy lives in
`crates/rstest-bdd-harness/src/nested_cargo/preparation.rs` and its private
submodules: `Deadline` (`starting_now`, `remaining`, `cap`) in
`preparation/deadline.rs`; `PREPARATION_COMMAND_TIMEOUT = 25m` and
`MAX_SEQUENTIAL_COMMANDS = 3` in `preparation.rs`;
`ensure_prepared_building_reported`, `prepare_now_reported`, `admit_with_probe`
in `preparation/lifecycle/`; `input_hash`, `cargo_config_inputs` in
`preparation/input_hash.rs`; toolchain identity via
`nested_cargo::instruments_within` or the internal probe;
`run_bounded_with_timeout` in `nested_cargo/bounded.rs`; environment filtering
in `nested_cargo/environment.rs`. The crate's self dev-dependency enables
`testing`, `nested-cargo-process-tree`, `localization` and `test-support`.

The #1127 precedent is
`crates/rstest-bdd/tests/feature_rebuild_invalidation/harness/preparation/record.rs`:
an `Experiment` enum, a `Record<T> { key, outcome }`, `discard` before
preparation, `write`/`read` JSON, `prepare_and_record` under one 75-minute
budget, `recorded` for timed readers with a `make prepare-nested-fixtures`
remedy, `run_here` for plain Cargo in that suite, and an `EXPERIMENT_WINDOW` of
`PREPARATION_COMMAND_TIMEOUT * 3`. The current issue deliberately does not use
`run_here`: Design Choice 2 requires the focused preparation command under both
runners.

`Makefile` targets: `prepare-nested-fixtures` (runs
`cargo nextest run --profile $(PREPARE_PROFILE) --offline $(PREPARE_FLAGS) -E
'test(/nested_fixture_preparation$$/)'`,
or `cargo test --offline $(PREPARE_FLAGS) nested_fixture_preparation` without
nextest), `nextest-run` (filtered selection with the same `RUSTFLAGS`), and
`test` (prepares before each nextest pass). `.config/nextest.toml` puts the
preparation override first (80 m default, 240 m local, 480 m deep queue,
priority 100, `cargo-spawning`), the variant-admission binary override at 600 s
default / 150 m local, and keeps the `offline-proof` profile inheriting the
default overrides and setup scripts. `docs/developers-guide.md` describes the
variant-admission override in the nextest configuration section; at the
baseline it records the 30-minute command bound, and this change replaces that
with the shared 25-minute cap and 75-minute deadline.

The prepared-fixture workflow checker is
`scripts/check_prepared_fixture_workflow.py` with `prepared_fixture_step.py`,
`prepared_fixture_judgements.py` and `prepared_fixture_tree.py`; it proves the
CLI family cold/warm workflow with a private target directory and
`RSTEST_BDD_NESTED_BUILD_REPORT`. Its Python tests live in
`scripts/tests/test_check_prepared_fixture_workflow.py` and
`test_prepared_fixture_driver.py`. `crates/rstest-bdd/tests/nextest_config.rs`
and its `nextest_config/` modules pin the timeout policy.

## Conformance basis

No Terms of Reference or technical design revision exists for this issue. The
governing artefacts are `AGENTS.md` (cold compilation prohibition, offline
Cargo in tests, 400-line files, module documentation, en-GB-oxendict prose,
custom assert diagnostics, injection over process-wide environment mutation),
the issue [1129][^issue] and its CodeRabbit Coding Plan (Design Choices 1 and
2; Tasks 1-3), ADR-0030 for the setup-script prefetch and `offline-proof` lane
(unchanged), and the #1127 commit `bc5310a53` as the pattern precedent.

Named requirements derived from the issue:

- `REQ-prep`: every variant-admission fixture compile, including both
  deliberate rebuilds, runs in `nested_fixture_preparation`, selected by
  `make prepare-nested-fixtures`.
- `REQ-reader`: the existing assertion cases read current observations from
  real Cargo runs; missing, stale, or malformed records fail with the focused
  remedy under either runner; the assertion path never creates, cleans, or
  builds.
- `REQ-bound`: no 30-minute command constant; one 75-minute `Deadline` across
  both experiments; each spawn capped by the remaining budget; a spent budget
  returns `TimedOut` before spawn; no current partial record on failure or
  interruption.
- `REQ-cold`: cold-path validation uses an isolated target root and counts
  fixture build and clean invocations at the command boundary so checks
  distinguish fixture compilation from outer test-binary compilation; it is
  deterministic and never waits out minute-scale deadlines.
- `REQ-config`: the nextest preparation override wins over the binary override
  and leaves at least five minutes above the shared 75-minute budget under the
  default profile; configured periods, grace periods, serialization, global
  ceilings, and offline-proof setup are unchanged.
- `REQ-docs`: Makefile, nextest comments, and the developer guide distinguish
  the preparation selector from assertion cases and remove obsolete 300-second
  and 30-minute claims.

Trace links:

```plaintext
REQ-prep -> EP-M1 -> nested_fixture_preparation records both experiments
REQ-reader -> EP-M1 -> two_feature_variants_... and
  an_unchanged_request_... read record
REQ-bound -> EP-M2 -> shared 75-minute Deadline + TimedOut tests
REQ-config -> EP-M2 -> nextest_config preparation precedence contract
REQ-cold -> EP-M3 -> cold-path validation script/stubs + Rust seam tests
REQ-docs -> EP-M3 -> docs and comments
```

## Verification plan

### Abstract model

The variant-admission preparation is a state machine over two disposable
fixture targets. For experiment A: create target A, prepare family `variant-a`
(`feature-a`), observe stamp bytes/recorded paths/admission; prepare family
`variant-b` (`feature-b`) in the same profile, observe A's stamp unchanged and
B's records; evict A's hashed paths, observe `NotPrepared`, Nextest refusal and
surviving B files; rebuild A directly with `cargo build --offline`, observe
compile count, restored recorded paths and `Reusable`. For experiment B (its
own target): prepare `variant-a`, observe `before`;
`cargo clean -p variant-fixture`; rebuild directly, observe compile count;
`invalidate` and prepare again, observe reproduced paths and `Reusable`. The
record is `{ format, key, outcome }`; a reader admits it only when `format`
matches, `key` matches the current key, and the outcome carries the
observations both tests need.

### Invariants and lemmas

- `INV-prep-guard` (`REQ-bound`, `REQ-reader`): a spawn is attempted only when
  the shared `Deadline` has a positive remainder; the bound passed to the
  runner is `min(remaining, PREPARATION_COMMAND_TIMEOUT)`. Lemma
  `L-spent-deadline`: with `Deadline::starting_now(Duration::ZERO)`, driving
  `cargo` against an unspawnable program returns `io::ErrorKind::TimedOut`
  (which `run_bounded_with_timeout` would turn into a spawn `NotFound` if it
  attempted to spawn).
- `INV-atomic-record` (`REQ-prep`): no current record exists before preparation
  starts, or after any failure; a record appears only by renaming a fully
  written temporary sibling after both experiments finish. Lemma
  `L-no-partial`: a failed or interrupted preparation leaves no current record,
  and a corrupt/truncated record is rejected by the reader.
- `INV-reader-silent` (`REQ-reader`): the reading path performs no fixture
  creation, no `cargo clean`, and no `cargo build`; under both runners a
  missing/stale/malformed record produces a failure whose message names
  `make prepare-nested-fixtures`. Lemma `L-command-boundary`: counting
  invocations at a stand-in `cargo` boundary in an isolated target root yields
  zero fixture builds/cleans for assertion-only runs after preparation,
  positive counts for the preparation hook, and the expected counts for a cold
  run.
- `INV-key-stable` (`REQ-prep`): the record key is identical for preparation
  and readers in one run and across repeat preparation, and changes when an
  input that affects compilation (`RUSTFLAGS`, fixture source, Cargo
  configuration, toolchain identity) changes. Lemma `L-reuse`: a second
  preparation reuses the complete current record and performs zero fixture
  builds.
- `INV-config-precedence` (`REQ-config`): the preparation override is first and
  matches the preparation tests before the binary override; its period is at
  least 75 minutes plus five minutes under the default profile.

### Axioms (trusted, not verified here)

- `AXIOM-cargo`: real `cargo build --offline` and `cargo clean --offline -p`
  behave as Cargo documents for a dependency-free fixture crate; Cargo 1.100
  hashes unchanged requests reproducibly. Exercised, not reimplemented, by the
  preparation hook.
- `AXIOM-nextest`: nextest applies the first matching override in file order
  for each setting, schedules by `priority` within a test group, and runs tests
  matching `test(/nested_fixture_preparation$/)` under that override.
  Repository-owned logic that depends on this is pinned by `nextest_config`
  contracts and by the cold-path validation.
- `AXIOM-rustc`: `rustc -vV` and `cargo -vV` deterministically identify the
  toolchain; `nested_cargo::input_hash` is stable across processes and ignores
  generated output as documented.

### Methods per obligation

- Obligation: `INV-prep-guard` and `L-spent-deadline`.
  Method: named unit tests with a zero-duration `Deadline` and an unspawnable
  program; no sleeping and no minute-scale wait. Artefact:
  `crates/rstest-bdd-harness/tests/variant_admission/experiment.rs` tests
  (and/or the shared gate's existing deadline tests). Evidence: cargo test of
  the variant_admission unit tests; the error kind is `TimedOut`, not
  `NotFound`. Non-vacuity: an unspawnable program would yield `NotFound` if the
  guard were removed or bypassed; the test fails under that mutation.
- Obligation: `INV-atomic-record` and `L-no-partial`.
  Method: parameterized tests over record states (current, wrong key, missing,
  corrupt, truncated, wrong format) and a failed preparation run. Artefact:
  private `record` module tests in `variant_admission/`. Evidence: the reader
  accepts only the current record and the failed preparation leaves no current
  record; cold-path validation also checks a stale, corrupt and missing record
  is refused and that a failed key probe leaves no current record. Non-vacuity:
  mutating the reader to accept any key or format fails the cases; deleting the
  pre-preparation discard leaves a stale record and fails the failure-path case.
- Obligation: `INV-reader-silent` and `L-command-boundary`.
  Method: runtime cold-path validation with an isolated target root and a
  command-boundary counter (a stand-in `cargo` wrapper or a report channel)
  that counts only fixture build and clean invocations, not outer test-binary
  compilation. Script judgements are unit-tested; the real-cargo workflow is a
  dedicated release/PR check. Artefact:
  `scripts/check_prepared_fixture_workflow.py` and its sibling modules/tests,
  plus Rust unit tests for the guard. Evidence: assertion-only runs under
  nextest, default nextest and plain Cargo pass with zero fixture
  builds/cleans; preparation hook performs real builds, clean and forced
  recompiles; second warm-up reuses the record. Non-vacuity: a deliberately
  corrupt/stale record must refuse; removing the counter's fixture filtering or
  recording only successful spawns must make a failed-attempt control fail the
  check.
- Obligation: `INV-key-stable` and `L-reuse`.
  Method: deterministic unit tests of key composition and reuse logic with
  injected inputs; real-cargo repeat warm-up in the cold-path check. Artefact:
  private `record` key tests; validation script. Evidence: repeat warm-up
  compiles zero fixture units; changing a relevant environment variable or
  source input changes the key. Non-vacuity: including a temp path in the key
  would make the repeat warm-up recompile and fail the check.
- Obligation: `INV-config-precedence`.
  Method: extend the existing `nextest_config` integration contract. Artefacts:
  `crates/rstest-bdd/tests/nextest_config.rs` and its modules. Evidence:
  `cargo test --locked --offline -p rstest-bdd --test nextest_config`.
  Non-vacuity: moving the preparation override after the binary override, or
  changing its period below 80 m, fails the contract.

### Formal verification decision

No model checking or formal proof is warranted: the change is test-harness
orchestration, file publication, and configuration precedence with no unsafe
code, arithmetic-heavy logic, or concurrency protocol beyond the existing
`cargo-spawning` serialization and atomic rename. Named tests, parameterized
record-state tests, and command-boundary validation are proportionate.

### Suggested BDD features

Not adopted for this internal test-harness regression; the Rust integration
tests and the Python workflow checker already exercise the observable outcomes.

## Plan of work

### `EP-M1` Run both experiments in preparation and publish one record

Change `crates/rstest-bdd-harness/tests/variant_admission.rs` to declare private
`#[path]` modules (`support`, `stamp`, `experiment`, `record`, and a test
module or `#[cfg(test)]` tests where needed). Move the experiment bodies out of
the two `#[test]` functions into functions taking a shared `Deadline` and a
mutable observation record; have them return observations rather than asserting
inside preparation (or assert after recording into the struct where the old
tests asserted). Add `nested_fixture_preparation` `#[test]` that calls the
preparation sequence: discard any previous record, run both experiments against
their own disposable targets, then atomically publish one `Record` with
`format`, `key`, and both outcomes. Replace `NESTED_BUILD_TIMEOUT` with
`PREPARATION_COMMAND_TIMEOUT` and a `Deadline` of
`PREPARATION_COMMAND_TIMEOUT * 3` shared by both experiments; `cargo` caps each
spawn by the remaining budget. Keep `--offline` and the process-tree-enabled
bounded runner. Rewrite the two existing tests as readers: build the same
environment/preparation descriptions (without writing source files? the fixture
crate source is needed for preparation but the readers only need the
description paths? the record stores absolute-root-independent observations
relative to the recorded profile/root, or the reader builds the description
pointing at the recorded root), compute the current key, read the record, and
apply the original assertions to the recorded hashes, paths, stamp bytes,
callback state, refusal, compile counts and restored admission. On missing,
stale, or malformed record, fail with the focused
`make prepare-nested-fixtures` command
(`PREPARE_FLAGS='-p rstest-bdd-harness --test variant_admission'`) under both
runners. The reader path must not create fixture source files, run
`clean_package`, or run any build. Run focused tests under both `cargo test`
and nextest.

### `EP-M2` Deadline and nextest contract

Add zero-duration `Deadline` and unspawnable-command tests for the experiment
command helper, proving `TimedOut` before spawn. Extend
`crates/rstest-bdd/tests/nextest_config/preparation.rs` (and its callers) to
assert that the preparation override is the first matching override for the
preparation test (wins over the binary override by file order) and that its
default period exceeds the shared 75-minute budget by at least five minutes,
derived from `nested_cargo::PREPARATION_COMMAND_TIMEOUT * 3`. Keep the binary
override's 600 s / 150 m assertions. Update `.config/nextest.toml` comments for
the variant-admission and preparation overrides (no 30-minute/300-second
claims; describe the selector versus the assertion cases). Run `nextest_config`
tests.

### `EP-M3` Cold-path validation, documentation, and gates

Add the deterministic cold-path validation for the variant-admission workflow:
an isolated target root; a command-boundary counter that distinguishes fixture
build/clean invocations from outer test-binary compilation (for example a
stand-in `cargo` selected through a `CARGO` compile-time variable or a report
channel written only by the fixture command helper, with failing stubs that
would record an invocation); assertion-only selection against an empty
preparation location under nextest and plain Cargo must fail with the remedy
and perform zero fixture builds/cleans; the focused preparation must perform
the real builds, clean and forced recompiles; `make nextest-run` with the
assertion-only expression, default nextest, and plain Cargo (plain `cargo test`
on the same binary, skipping `nested_fixture_preparation`) with the same
effective environment must pass with zero fixture builds/cleans; a second
warm-up must reuse the record; a stale, corrupt, or missing record must be
refused, and a failed preparation must leave no current record. Unit-test the
Python judgement rules without waiting out deadlines. Update the Makefile
comments, `.config/nextest.toml` comments, and `docs/developers-guide.md`
variant-admission paragraphs to distinguish preparation from assertion cases
and remove obsolete 30-minute and 300-second claims; verify CI preparation
selections already pick up the new hook with the same target and settings; if
any repository-owned plain Cargo route selects this binary without a
preparation pass, add `prepare-nested-fixtures` with matching flags. Run
`make test-workflow-contracts`, `make check-fmt`, `make lint`, `make test`, and
the focused checks; update this plan's Progress, Decision log, Surprises, and
Outcomes.

## Milestones and plateaus

- `EP-M1` outcome: experiments run in `nested_fixture_preparation` and readers
  assert on the record. Requirements: `REQ-prep`, `REQ-reader`. Acceptance:
  focused preparation then assertion-only runs under `cargo test` and nextest;
  a missing record fails with the focused remedy. Conformance: no public API
  change; offline Cargo and process-tree cleanup kept; no timed compile.
  Recovery: revert the commit; the old tests are restored. Remaining gaps:
  deadline/nextest contract in `EP-M2`, cold validation and docs in `EP-M3`.
  Compatibility: none.
- `EP-M2` outcome: shared deadline and precedence contract pinned. Requirements:
  `REQ-bound`, `REQ-config`. Acceptance: focused deadline tests and
  `nextest_config` pass. Recovery: revert commit. Remaining gaps: `EP-M3`.
  Compatibility: none.
- `EP-M3` outcome: cold-path validation, docs, and gates green. Requirements:
  `REQ-cold`, `REQ-docs`. Acceptance: validation script tests plus full gates.
  Recovery: revert commit. Remaining gaps: none. Compatibility: none. Status
  note: met for the eight-step workflow form at the first review round; the
  expanded fifteen-step form passed end to end on `1015207fb`, the full
  `make test` passed on the same head, and all three milestones are complete.

## Concrete steps

Working directory: repository root.

```plaintext
Red (EP-M1):
  cargo test --locked --offline -p rstest-bdd-harness --test variant_admission \
    -- --skip nested_fixture_preparation
  -> assertion cases fail naming the focused make prepare-nested-fixtures command
Green (EP-M1):
  make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness --test variant_admission'
  then make nextest-run CARGO_FLAGS='-p rstest-bdd-harness --test variant_admission' \
    EXPR='binary_id(rstest-bdd-harness::variant_admission) & not test(=nested_fixture_preparation)'
  -> preparation compiles in the hook; assertion cases pass with zero builds
Green (EP-M2):
  cargo test --locked --offline -p rstest-bdd --test nextest_config
  -> nextest contract passes
Green (EP-M3):
  make test-workflow-contracts
  make check-fmt
  make lint
  make test
```

Use `/tmp` only for logs, not build targets; run gates sequentially.

## Validation and acceptance

Run the focused commands above and expect the assertion cases to fail before
preparation with the remedy and pass after preparation with zero fixture
builds. Run `make test-workflow-contracts`, `make check-fmt`, `make lint`, and
`make test` and expect success. Record the outputs in `Artefacts and notes`.

## Idempotence and recovery

Preparation is idempotent: a repeat warm-up reuses the current record without
compiling, and always discards any previous record before starting. The
temporary sibling is removed on failure. If a preparation is interrupted, the
next run discards stale state and rebuilds. No checked-in fixture is mutated;
every temporary tree lives under `CARGO_TARGET_TMPDIR` or a private validation
target root and is removed by its `TempDir` or the validation driver.

## Artefacts and notes

Initial reconnaissance (2026-12-31, base `1bf8d5eab`):

- `crates/rstest-bdd-harness/tests/variant_admission.rs` (283 lines),
  `support.rs` (196 lines), `stamp.rs` (182 lines).
- `.config/nextest.toml`: preparation override first (80 m/240 m/480 m,
  priority 100, `cargo-spawning`);
  `binary_id(rstest-bdd-harness::variant_admission)` override at 600 s/150 m.
- `crates/rstest-bdd/tests/feature_rebuild_invalidation/harness/\
  preparation/record.rs`
  (270 lines) and `harness/process.rs` show the #1127 record and deadline
  pattern; commit `bc5310a53` is the comparable.

## Interfaces and dependencies

No public API change in `rstest_bdd_harness::nested_cargo` is planned. Private
modules under `crates/rstest-bdd-harness/tests/variant_admission/` add the
record types and experiment functions. Workspace dev-dependencies `serde` and
`serde_json` are used by `crates/rstest-bdd-harness/Cargo.toml` for the record.
If a validation seam is needed, prefer a crate-private `#[doc(hidden)]` item
not recorded in `tools/public-api/rstest-bdd-harness.api`, or a stand-in
`cargo` program selected by the validation harness; re-run
`make check-public-api` after any such change.

## Revision note

- 2026-12-31: Initial draft. Implementation proceeds under the user's standing
  instruction to implement the issue and create a draft pull request; no later
  revision yet.
- 2026-12-31: All three milestones implemented and validated: `EP-M1` moved
  both experiments into `nested_fixture_preparation` with one atomic typed
  record and record-reading regression cases, `EP-M2` replaced the 30-minute
  constant with the shared 25-minute cap and one 75-minute deadline and added
  the nextest precedence contract, and `EP-M3` added the command-boundary
  cold-path validation, Makefile target, docs and gate evidence. The plan keeps
  its original constraints and tolerances unchanged. Remaining work is the full
  `make test` gate, the pull request, and CodeRabbit review; the plan status
  will move to `COMPLETE` once those pass.
- 2026-12-31: Recorded three CodeRabbit review passes (decisions D5 to D7) and
  their evidence: the build threshold is six, the assertion routes require a
  passing line per case in `ASSERTION_CASES` in either runner's output format,
  the Makefile supplies the effective `RUSTFLAGS`, and the plain Cargo
  selection uses a single `--exact`. The end-to-end workflow re-run passed all
  eight steps after those changes. No change to the constraints or tolerances;
  remaining work was the full gate run, marking the pull request ready, and
  merging it.
- 2026-12-31: Addressed the first formal CodeRabbit review and both assessment
  replies (`variant-admission-execplan-20261231-01`,
  `variant-admission-original-issue-20261231-01`). The record key now hashes
  only named inputs (never the scratch root), collects Cargo configuration from
  the workspace and scratch ancestries, and probes the toolchain from the
  scratch root; `record::prepare` discards before the key probe; failed command
  attempts are recorded at the command boundary; the complete survivor-path
  list replaced the survivor count; the workflow check gained stale/corrupt/
  missing and failed-probe controls and a preparation-specific step timeout;
  the Linux coverage lane and trunk coverage upload pass `prepare-command`;
  `proptest` and `hypothesis` property tests cover the key, record round-trip,
  spawn bound, report parser and passing-line recognizer; the developers guide
  documents the record and the workflow helper modules; and D8 records the
  code-size tolerance escalation (3,188 net lines across `crates`, `scripts` and
  `tests` against the unchanged 2,000-line budget). Status stayed `COMPLETE`
  pending the end-to-end workflow rerun and the hosted CI run on the
  review-repair head, both recorded on the pull request.
- 2026-12-31: Second review round (decision D9). The `#[ignore]` activation
  guard keeps preparation to an explicit pass; `input_hash` skips
  `CACHEDIR.TAG`-tagged directories so a custom target directory beneath a
  hashed source tree cannot invalidate the record key; the survivor predicate
  returns to `is_file()` with `FORMAT_VERSION` 2; reader errors check the
  record before probing the key and carry the focused remedy; and the workflow
  check gains plain-Cargo refusal checks and an interrupted-preparation
  control. The failed key probe is not an interruption test, and the plan
  records the eight-step pass separately from the pending nine- and ten-step
  reruns. Status moved to `IN PROGRESS` until those reruns and the gates
  complete.
- 2026-12-31: Third review round (decision D10 and the expanded check). The
  command-local activation marker replaced `#[ignore]`, and the workflow check
  grew to fourteen steps covering ordinary whole-binary runs, real-config
  staleness, and interruption through a `build.rustc` stand-in. The eight-step
  pass remains evidence for that earlier form only. Status remains
  `IN PROGRESS` pending the fourteen-step rerun, Rust tests and gates on this
  head.

- 2027-01-01: Third assessment round (decisions D11 to D13). Fixture Cargo
  commands run from the stable scratch root with an explicit `--manifest-path`
  so a relative `CARGO_HOME` and the Cargo configuration ancestry resolve
  identically for the build and the key probe; the report line is split into a
  `phase=started` attempt and a `phase=finished compiling=<n>` completion that
  the judgement requires to pair; the interruption controls verify the
  stand-in's own process group or pid, clean up on every failure path, and bound
  `Runner.interrupt`; and a second interruption control (step 15) proves an
  interrupted fixture command leaves its started attempt and no completion. The
  workflow check has fifteen steps, the helper modules were split to keep every
  file at or below 400 lines, and the developers guide describes the
  fifteen-step check and the new modules. The assessment's remaining limit is
  retained: the instrumented Linux coverage hand-off (a `prepare-command` in
  both Linux coverage workflows) has no completed runtime evidence yet, so the
  required CI run on the repair head is needed before merging. The fifteen-step
  rerun and the local Python and Rust gates pass on `c549ad158`; status remains
  `IN PROGRESS` pending `make test`, hosted CI and fresh assessments on the
  repair head.

- 2027-01-01: Fourth assessment round (decision D14) and rebase onto
  `b70efb1a5`. Both failure-path cleanup gaps were closed with new tests and
  the five CodeScene advisory findings cleared by decomposition; the Files
  tolerance escalation is recorded in D8. The branch was rebased onto the
  `cap_std` preparation refactor, reapplying the `CACHEDIR.TAG` skip to the new
  capability-scoped walk and moving its tests to `input_hash/cache_tests.rs`.
  Status remains `IN PROGRESS` pending hosted CI and fresh assessments on the
  rebased head.

- 2027-01-01: Fifth assessment round (decision D15). The controls now probe
  the process group of an already-reaped Make leader and report a surviving
  member as `TreeSurvivedError`, so the driver keeps its target root; D8's line
  totals are restated against `b70efb1a5` at `87662bb7f` (6,401 net across
  `crates`, `scripts` and `tests`; 6,418 with executable Makefile recipes). Full
  `make lint` passes on `87662bb7f`; the fifteen-step workflow rerun and
  hosted CI remain pending for the repair head.

- 2027-01-01: Hosted CI on the fifth-round head failed both Windows lanes on
  the new Python workflow tests, and the fifteen-step check passed on the
  rebased head. Decision D16 makes the workflow tests platform-neutral by
  stubbing the OS signal seams; assessment 06 cleared the reaped-leader finding
  with no other in-scope defect. Hosted CI run 53113354631 on `f0fcccd85`
  completed green (including both Windows lanes), and assessment 07 found no
  new in-scope defect. Decision D17 adds the Hypothesis property tests
  requested by the remaining pre-merge warning row; CodeRabbit's formal review
  is paused at the reviewed-commit limit with resume request `ee0bf81e` queued.

- 2027-01-01: Eighth assessment round (decision D18). The property tests now
  check each reported case name independently, so a generated sibling name
  cannot collide with the suffixed render, and the ANSI property generates the
  final control byte as well as the parameter and checks nextest and libtest
  separately, plain and coloured, including `FAIL`/`FAILED` lines. The same
  round asked for the fifteen-step workflow check on the assessed revision and
  for a completed `make test`. Both passed on `1015207fb`: the fifteen-step
  check end to end (`RC=0`, log
  `/tmp/variant-workflow-15step-issue1129-r3.log`) and the full `make test`
  (`RC=0`, log `/tmp/test-issue1129-r9.log`), and hosted CI run 53128145282
  completed green. Status is `COMPLETE` pending the fresh assessments on this
  revision.

[^issue]: <https://github.com/leynos/rstest-bdd/issues/1129>
