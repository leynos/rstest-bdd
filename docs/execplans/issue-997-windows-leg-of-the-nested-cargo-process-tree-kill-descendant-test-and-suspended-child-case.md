# Prove the Windows leg of the nested-cargo process-tree kill

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE for the implementation; `EP-M4` and `EP-M5` open

Branch:
`issue-997-windows-leg-of-the-nested-cargo-process-tree-kill-descendant-test-and-suspended-child-case`

Roadmap item: none. This closes the two review points that issue 997 records as
open after pull request 996 (which fixed issue 923).

## Purpose / big picture

Tests in this repository start nested `cargo` builds. When such a build exceeds
its wall-clock bound,
`rstest_bdd_harness::nested_cargo::run_bounded_with_timeout` must stop the
whole process tree, not only the direct child: a surviving `rustc` keeps the
build-directory lock and the inherited pipe write ends, which turns a bounded
failure into an unbounded hang. Pull request 996 implemented that with
`process-wrap`: on Unix the child leads a process group, and on Windows it sits
in a job object.

Two review points remained open, and this plan closes both:

1. Every spawned-process test in
   `crates/rstest-bdd-harness/tests/nested_cargo_env.rs` is gated
   `#![cfg(unix)]`, so the Windows job-object leg has never had a descendant
   test of its own. The ordinary Windows CI lanes compile and run the tree
   kill, but nothing asserts that a *descendant* stops.
2. With `process-wrap` 9.1.1 the child is created suspended, and if job
   creation or resuming the thread fails, `JobObject` returns the error without
   terminating the still-suspended child. `process-wrap` 10.0.2 (a backport of
   upstream pull request 76) attempts to terminate the child on each of those
   failure paths, ignoring an error from that termination call.

After this change, a reader can observe three things. On Windows, the
`nested_cargo_tree_kill_windows` test target starts a leader that spawns a
descendant, forces the wall-clock bound to expire, and passes only when both
process ids have stopped. The workspace pins `process-wrap` at 10.0.2, whose
job-object wrapper cleans up a suspended child when assignment or resumption
fails. And the developers' guide states which completion rule the bounded wait
uses, so a future upgrade does not silently turn "leader exited, descendant
lingering" into a timeout.

Terms used below. A *leader* is the direct child that
`run_bounded_with_timeout` spawns. A *descendant* is any process that leader
starts. *Completion* means the event that releases the bounded wait. *Tree
termination* means ending every process in the leader's process group or job
object.

## Constraints

- Keep the Unix tests unchanged.
  `crates/rstest-bdd-harness/tests/nested_cargo_env.rs` and
  `crates/rstest-bdd-harness/tests/nested_cargo_env/tree_kill.rs` must not be
  edited for behaviour; the Unix tree test remains the behavioural baseline.
- Use the existing bounded process adapter
  (`crates/rstest-bdd-harness/src/nested_cargo/bounded.rs` and its `spawned`
  modules). Do not introduce a production fault-injection API, and do not add a
  local Win32 spawn implementation.
- Preserve successful leader exit and bounded draining as separate guarantees
  from timeout tree termination. A leader that exits successfully while a
  descendant still holds the pipes must still return within the drain grace
  period, not wait for the descendant.
- Windows handle operations belong in a small test helper with owned handles,
  documented `SAFETY` invariants, and the narrowest necessary lint exception.
  The workspace denies `unsafe_code` (`Cargo.toml`), so put an item-scoped
  `#[expect(unsafe_code, reason = "...")]` on that helper alone.
- The workspace denies `clippy::print_stdout`, `clippy::print_stderr`,
  `clippy::missing_docs_in_private_items`, and `clippy::expect_used` outside
  test bodies. Write diagnostics to `io::stdout()` handles, document every test
  item, and keep fallible helpers returning `io::Result`.
- Remove or redirect an inherited `LLVM_PROFILE_FILE` only on the fixture
  commands this test spawns (the child copy of the test binary and the
  descendant). Do not touch it anywhere else.
- Keep the existing CI matrix. The Windows lanes run `cargo test` because of
  the documented nested Cargo/nextest deadlock mitigation; that driver already
  runs integration test targets.
- Do not modify the Lody service, its daemon, or another agent's processes.
- No file may exceed 400 lines; long test data belongs elsewhere.

## Tolerances (exception triggers)

The comparison base is the worktree at `d170154dbfb81804` plus this plan. Count
non-ExecPlan files only; this ExecPlan is excluded from every budget.
Classification is by purpose: production source, tests, and executable logic
are *code*; manifests, lockfiles, and workflow configuration are
*configuration*; prose guides and reference material are *documentation*. Net
lines are additions minus deletions.

- Files: more than 10 non-ExecPlan files changed, stop and escalate.
- Code: more than 260 net lines changed, stop and escalate.
- Configuration: more than 80 net lines changed, stop and escalate.
- Documentation: more than 60 net lines changed excluding ExecPlan files, stop
  and escalate.
- Disposition (2026-12-31): the owner accepted the overrun when the owner
  directed delivery of issue 997 and PR 1047 with the plan and the issue coding
  plan in force, and the work continues under that direction. The exceeded
  tolerances are the code, file and documentation counts recorded in Progress;
  no interface, dependency, architecture or workflow limit was exceeded.
- Interface: any change to a public Rust API of a workspace crate, stop and
  escalate. This plan changes only a third-party dependency's version and a
  private module's implementation.
- Dependencies: any dependency change other than the authorized
  `process-wrap` 9.1.1 to 10.0.2 bump, stop and escalate. Adding a direct
  `windows-sys` dependency is deliberately excluded; the probe is handwritten.
- Architecture: any need to move policy into an adapter or to add a new layer,
  stop and escalate.
- Iterations: three attempts at the same failing Windows assertion, stop and
  escalate with the captured output.
- Environment: if `make test` cannot produce a verdict because the shared
  compile queue starves a nested preparation (issue 1039), record the exact
  failing leg and continue only with the evidence that did complete.
- Ambiguity: if the native Windows result contradicts the documented completion
  rule, stop and present the evidence before changing the rule.

## Risks

- Risk: the new Windows test cannot be executed on this Linux host, so a
  defect in the Rust test file would surface only in CI. Severity: medium.
  Likelihood: medium. Mitigation: cross-check the target with
  `cargo check --target x86_64-pc-windows-msvc --all-targets`, keep the test
  minimal, and treat the Windows CI lane as the completion gate rather than
  claiming local proof.
- Risk: `process-wrap` 10.0.2 changes `JobObjectChild::try_wait` to report exit
  only when the whole job is empty. Severity: high. Likelihood: high (it is in
  the source). Mitigation: the adapter asks the leader's inner child, not the
  wrapper, for completion; the existing Unix success-with-lingering-descendant
  test stays unchanged and must keep passing.
- Risk: the handwritten Win32 declarations mismatch the ABI.
  Severity: medium. Likelihood: low. Mitigation: three well-known `kernel32`
  calls with documented signatures, owned handles through
  `std::os::windows::io::OwnedHandle`, a SAFETY comment per call, and an
  optional-feature-free design so no linker flags change.
- Risk: the extra Windows test lengthens the Windows lane by the timeout it
  must wait out. Severity: low. Likelihood: high. Mitigation: use the shortest
  bound that comfortably covers instrumented test-binary startup, and record
  the number in the plan.
- Risk: PID reuse makes the probe report a dead process as alive.
  Severity: low. Likelihood: low. Mitigation: poll under one short deadline and
  report the surviving ids plus the captured output on failure, so a flake is
  diagnosable.
- Risk: the dependency bump changes other resolve results or fixture lockfiles.
  Severity: low. Likelihood: medium. Mitigation: inspect `git diff` after
  `cargo update`, run `make update-fixture-lockfiles`, and keep any unrelated
  lockfile churn out of the commit.

## Progress

- [x] (2026-12-08 18:10Z) Reconnaissance: read issue 997, pull request 996,
  `nested_cargo.rs`, `bounded.rs`, `bounded/tree.rs`, `tree_kill.rs`, the
  scoped-child test, the workspace lints, the CI matrix, and the developers'
  guide section.
- [x] (2026-12-08 18:50Z) Lody session titled and issue comment posted with the
  session link; branch renamed and pushed with upstream tracking.
- [x] (2026-12-08 19:40Z) `EP-M1` ExecPlan committed as `60de7c8d` after
  `make check-fmt` and `make markdownlint` passed.
- [x] (2026-12-08 22:09Z) `EP-M2` `process-wrap` 10.0.2 adopted and the adapter
  completes on the leader. The pre-rebase commit was `41c3bba8`; after the
  rebase the same change is `04d5177c7`. The Windows-target
  `cargo check -p rstest-bdd-harness --all-targets` finished `EXIT=0` in 36m03s
  at revision `60de7c8d`.
- [x] (2026-12-08 22:57Z) Focused Unix suite:
  `cargo nextest run -p rstest-bdd-harness --test nested_cargo_env` ran 22
  tests, all passed, at revision `60de7c8d`; the success-with-lingering-
  descendant test took 4.06 s and the tree-kill test passed.
- [x] (2026-12-08 23:05Z) `EP-M3` Windows descendant test added; compiled by
  the cross-target check. The pre-rebase commit was `e4318249`; after the
  rebase the same change is `7bec8a0f6`.
- [x] (2026-12-11 02:44Z) `make lint` completed `EXIT=0` at revision `d77608da`
  (all nine recipe steps: Clippy, rustdoc, Whitaker, Python, script checks).
- [x] (2026-12-10) Draft pull request 1047 opened. CI at `d77608da`: Linux and
  Windows default-features lanes green; the Windows default-features lane ran
  `nested_cargo_tree_kill_windows` natively and passed. The strict Windows lane
  failed only in `Setup Rust` with exit code 127 (the known infrastructure
  flake) and was rerun.
- [x] (2026-12-12 20:33Z) Rebased onto `origin/main` `28206df23` (28 commits,
  including #1043 and #889) with no conflicts; branch backup kept as
  `backup/issue-997-d77608da`. The rebased code head is `e22f88ee2`, carrying
  the developers' guide change.
- [x] (2026-12-13 00:00Z) Rebased-head gates: `make check-fmt`,
  `make markdownlint`, `make lint` (`EXIT=0`, all nine recipe steps), and
  `cargo metadata --locked` passed at `e22f88ee2`. Hosted CI at `e22f88ee2` was
  green on all five jobs, including both Windows lanes and both MSRV lanes, so
  every required status check passed.
- [x] (2026-12-13 15:27Z) Native rollback experiment on a throwaway branch
  (run `49127641740`): with a job-setup failure injected at `make_job_object`,
  `process-wrap` 9.1.1 left the suspended child running and 10.0.2 stopped it.
  The branch and its vendored copies were deleted; the shipped test uses the
  unmodified published crate.
- [x] (2026-12-31) Addressed the shared findings of both hosted assessments.
  The Windows fixture now follows the issue coding plan's readiness and handle
  procedure: each helper publishes its pid to a per-test readiness directory,
  an observer thread opens owned handles for the leader and descendant while
  the bounded call runs and confirms both are alive before the timeout, the
  timeout test requires both retained handles to signal within `STOP_BOUND`,
  every fixture handle arms Drop cleanup, and the helper entry is an ignored
  fixture. Fixture lifetime is 45 s (the plan's fail-safe lifetime, above the
  20 s bound) and the plan's `INV-TREE-KILL` and `INV-SUSPENDED-CLEANUP`
  statements now record the direct-child fallback and the upstream
  ignored-kill-error limit. The overrun of the plan's code, file and
  documentation tolerances is recorded with the owner's disposition under
  Tolerances.
- [x] (2026-12-31) Addressed the second-round assessment findings: helpers
  publish their Win32 creation stamp beside their pid, and the observer opens
  an unarmed handle and arms cleanup only after the stamp matches, so a pid
  Windows reused after the success leader dropped its `Child` handle is
  rejected before it can be terminated. Readiness directories are created
  exclusively, the bounded call and observer run on worker threads behind an
  independent 35 s outer bound, and the plan and guide state the revision,
  EP-M3 text and qualified cleanup claims. Hosted CI run `53040684992` passed
  every job at `0abc565af`, with both Windows tests passing natively on both
  Windows lanes. A disposable workflow dispatch (run `53040952472` on
  windows-latest from a throwaway branch at the same code head; branch and
  worktree deleted afterwards) re-ran the controls against the revised fixture:
  the direct-child-only mutant failed
  `run_bounded_kills_the_descendants_of_a_timed_out_child` with
  `still running: [5256]` (exit 101), the wrapper-completion-rule mutant failed
  the success test with
  `a successful leader must not be reported as a
  timeout: nested cargo exceeded its 20 s wall-clock bound`
  (exit 101), and the unmodified positive control passed
  `2 passed; 0 failed; 1 ignored`. The third-round assessments at `627b9eaa4`
  found no production defect and judged the bump-only run not indispensable;
  their remaining corrections were comments: `TerminateProcess` ends the
  specified process and its threads, not its children, and a handle arms
  cleanup only after the creation-stamp check. Both comments, the probe module
  docs and the plan Purpose wording are corrected in the next commit.
- [ ] `EP-M4` `make test` on the rebased head. Attempts were blocked by the
  documented shared-cache contention (issue 1039): one preparation hit its 1500
  s per-command bound under `profile.local`, under `DEEP_QUEUE_PREPARE=1` the
  `trybuild_macros` preparation reached that same per-command bound, and at
  `1bc6b2516` the `trybuild_macros` `nested_fixture_preparation` run again
  timed out at the ui-clippy `cargo clippy` command behind the shared compile
  queue. Hosted CI runs the same suite with a warm build and is green; the
  local verdict remains outstanding until the queue eases.
- [x] (2026-12-13 17:14Z) CodeRabbit's first pre-merge review asked for a
  Windows test of the successful-leader-with-lingering-descendant path; that
  test is in `nested_cargo_tree_kill_windows.rs` and green in hosted CI.
- [x] (2026-12-13 17:25Z) Hosted CI at `0e44288b` was green on all five jobs
  (Linux, both Windows lanes, both MSRV lanes), so both Windows tests ran
  natively and passed.
- [x] (2026-12-15 18:57Z) Rebased twice more as `main` advanced. The second
  rebase onto `cacbd2663` picked up `main`'s own fix for the Mermaid CLI
  browser-install command, which a Linux lane failure had exposed as this
  branch's only red check. Hosted CI was green on all of Linux, both Windows
  lanes, and both MSRV lanes at `48150d97`; after a further rebase onto
  `main`'s sccache fix, hosted CI at `c5b7d809a` is green on the same five jobs.
- [x] (2026-12-15) CodeRabbit's stale pre-merge findings (Unit Architecture
  error, Developer Documentation warning) are resolved in code and
  documentation and answered with evidence in a top-level reply; a fresh review
  is queued for the final head.
- [x] (2026-12-16) Rebased onto the current `origin/main` and force-pushed as
  `f688d8fc0`. Hosted CI there failed both Windows lanes and the Linux Lint
  lane on the `no_drain` shim (Clippy `unnecessary_wraps` on Linux, dead code
  on Windows). The shim is replaced by a `DrainState` type gated to its readers
  (decision D6), committed as `535945e1a`; `make check-fmt`, `make markdownlint`
  (`0 errors`), and the harness `cargo fmt --check` pass on that tree.
- [x] (2026-12-16) The next hosted run still failed the Linux Lint lane, whose
  annotation named `drain_tests.rs:19`: Clippy's `unnecessary_wraps` also
  covered the `always_ok` test helper, a named `fn` returning a constant
  `Ok(())`. Removed the helper and passed `|| Ok(())` closures at the call
  sites (commit `bd567e8b0`); the bound is still satisfied and the lint does
  not analyse closures.
- [x] (2026-12-16) The hosted Check formatting step then rejected the ExecPlan
  because two new Progress entries ran past 80 columns; reflowed them with
  `mdtablefix` (commit `0fec050f2`).
- [x] (2026-12-16) Two Windows-only defects surfaced on the native lanes, which
  the Linux lanes cannot see because the test file is `#![cfg(windows)]` and
  compiles there to nothing. First, the lingering-descendant assertion used a
  `concat!` format string, which does not support implicit argument capture, so
  `{cleaned:?}` had no binding and the file failed to compile with "there is no
  argument named `cleaned`"; `cleaned` is now passed explicitly. Second, the
  file reached 442 lines, over the 400-line cap enforced by
  `check_rs_file_lengths.py` in the Lint step; the Win32 `probe` module moved
  to a `#[path]` child module, leaving the parent at 350 lines and the probe at
  92 (commit `4e729de3c`).
  `cargo check --test nested_cargo_tree_kill_windows --target x86_64-pc-windows-msvc`
  is `EXIT=0` on that tree.
- [x] (2026-12-16) Hosted CI on `383dc4a70` is green on every job: the Linux
  lane, both Windows lanes (which ran `nested_cargo_tree_kill_windows`
  natively), both MSRV lanes, and `published-gpui`. All four required status
  checks pass, and CodeScene reports code health 10.0. The pull request is
  `CLEAN` and `MERGEABLE`.
- [x] (2026-12-17) CodeRabbit's re-review added the `PidMarker` enum (closing
  the `parse_pid` string argument to a two-variant set so the
  `String Heavy Function Arguments` advisory stays at 10.0) and, across further
  rounds, requested the changes now shipped: `record_drain` taking the drain
  result, a `concat!`-built parse-failure message, and a warning-count test. A
  re-review then flagged the poll-outcome test as tautological; `wait_loop` was
  extracted as a generic seam the tests drive with a fake child, asserting
  `Exited`, `TimedOut`, `Failed`, and drain-before-each-poll (commits
  `81dc3c5c6`, `0b678540e`, `18e5ed98d`, and the follow-up).
- [x] (2026-12-17) Hosted CI on `18e5ed98d` is green on every job, including
  `lint` (which the ruleset now also requires) and both Windows lanes; all five
  required checks pass. `cargo test -p rstest-bdd-harness --lib drain` runs 11
  tests, all passing on Linux.
- [x] (2026-12-30) Rebased onto `origin/main` `1bf8d5eab` (20 commits since
  `9eceb8d0e`) with no conflicts; `git range-diff` shows all 30 branch commits
  replayed identically. Head `1bc6b2516`, force-pushed with lease. The three
  final commits were `9a3c2bac7` (replace the tautological drain test with the
  `wait_loop` seam), `d386eb368` (bundle the drain, poll, and sleep hooks into
  `Wait<D, P>`), and `1bc6b2516` (remove the deadline race from the
  drain-ordering test with a generous bound; replaced by the clock seam below).
- [x] (2026-12-30) Hosted CI on `1bc6b2516` (run `52855329418`) is green on
  every job: Linux, both Windows lanes, `lint`, both MSRV lanes,
  `published-gpui`, Proofs, and CodeScene; all five required checks pass.
- [x] (2026-12-30) Local gates on `1bc6b2516`: `make check-fmt`,
  `make typecheck`, and `make lint` all completed `EXIT=0`. `make test` failed
  only in `trybuild_macros::preparation::nested_fixture_preparation`, where the
  ui-clippy `cargo clippy` preparation hit its 1500 s
  `PREPARATION_COMMAND_TIMEOUT` behind the shared compile queue (issue 1039);
  the hosted Linux lane passes the full suite on the same head.
- [x] (2026-12-31) CodeRabbit's pre-merge check re-ran against `1bc6b2516`
  (summary comment updated 2026-12-31 15:05Z; the review banner still shows the
  reviewed-commit-limit pause, with `@coderabbitai resume` queued) and raised
  two warnings: Developer Documentation (this ExecPlan did not yet reflect
  `9a3c2bac7`, `d386eb368`, `1bc6b2516`, the local gates, or the open
  milestones) and Testing (Property / Proof) (fixed drain examples only). Both
  are addressed: `drain_tests.rs` now has `proptest` properties over arbitrary
  drain-result sequences for `record_drain` and `wait_loop`, and this plan is
  refreshed (`fcc49bb31`). A further commit (`579a0016d`) replaces the ordering
  test's generous deadline with a frozen injectable clock. CodeRabbit then
  confirmed that clock finding resolved, but asked that the drain/poll ordering
  test assert the call order rather than equal counts; the ordering test and the
  `wait_loop` property now record the `D`/`P` event sequence and assert `DP`
  alternation, which rejects a poll-before-drain mutant.
- [x] (2026-12-31) Closed the coding plan's remaining native validations on a
  throwaway branch (run `53011147861`; the branch and its worktree were deleted
  after the run). Fault injection at the resume boundary, as well as the
  job-setup boundary, left the suspended child running under `process-wrap`
  9.1.1 and stopped it under 10.0.2 on native Windows. A direct-child-only
  mutant made `run_bounded_kills_the_descendants_of_a_timed_out_child` fail
  with the descendant still running. The `--no-default-features` check and
  `cargo tree` probes passed on Windows and Linux.
- [ ] `EP-M5` Pull request merged.

## Surprises & discoveries

- Observation: between the original base `d170154d` and the rebase target
  `28206df23`, the repository pinned a nightly toolchain (`nightly-2026-12-03`)
  with `-Zthreads=8` and, on Linux, `mold`, and added fixture-cache receipt
  plumbing around `make test`. Evidence: `AGENTS.md`, `Makefile`, and
  `.config/nextest.toml` in the rebase range. Impact: gate verdicts from before
  the rebase do not carry over; every gate was re-run on the rebased head with
  the new toolchain, and no source conflict occurred.
- Observation: `process-wrap` 10.0.2's `JobObjectChild::try_wait` returns
  `Ok(None)` until every process in the job has exited, whereas 9.1.1 returned
  the leader's status as soon as it exited. Evidence: `src/std/job_object.rs`
  at tags `v9.1.1` and `v10.0.2`. Impact: a naive version bump would make a
  successful leader with a lingering descendant look like a timeout on Windows.
  The adapter therefore completes on the leader and keeps the tree kill for the
  timeout path.
- Observation: the suspended-child cleanup is present in 10.0.1 as well as
  10.0.2; it is `terminate_child` on the `Unsupported`, `make_job_object`, and
  `resume_threads` failure paths, introduced by the 10.0.0 rewrite. 10.0.2 is
  still the right floor because it is the latest 10.x and includes the
  job-completion and resume-counting fixes. Evidence: `src/std/job_object.rs` at
  `v9.1.1`, `v10.0.1`, and `v10.0.2`. Impact: the plan documents 10.0.2 as the
  adopted version, and the continuation rule explains why the version floor is
  load-bearing.
- Observation: only the root `Cargo.lock` records `process-wrap` today; the
  fixture lockfiles listed in pull request 996 no longer name it. Evidence:
  `grep -rln 'name = "process-wrap"' --include=Cargo.lock .`. Impact: the bump
  may need no fixture lockfile refresh; verify rather than assume.

## Decision log

- D1. Decision: pin `process-wrap` to `10.0.2` with the same
  `default-features = false` and the same `std`, `process-group`, and
  `job-object` features. Rationale: 10.0.2 is the latest 10.x, keeps the
  existing API shape for the calls this crate uses, has MSRV 1.87 (below the
  workspace's 1.88), and contains the upstream cleanup for a suspended child on
  job-assignment failure. `11.0.0` is out of scope: it bumps MSRV and adds
  wrappers this crate does not need. Date/Author: 2026-12-08, agent, following
  the issue's coding plan.
- D2. Decision: completion is the leader's exit; the adapter calls the
  wrapper's `try_wait` for its bookkeeping and then asks the leader's inner
  child for its status. Rationale: this preserves the bounded-wait guarantee on
  every platform and keeps the Unix success-with-lingering-descendant behaviour
  that pull request 996 proved. The alternative — trusting the wrapper's
  `try_wait` — would regress Windows to "wait for the job to empty".
  Date/Author: 2026-12-08, agent.
  - Addendum 2026-12-13: the bookkeeping call moved out of `Spawned::try_wait`,
    which is now a pure query over the inner leader. It is the separate
    `drain_job_notifications` command, called from `wait_bounded` only under
    `#[cfg(all(windows, feature = "nested-cargo-process-tree"))]`, whose error
    the caller logs as a warning rather than failing the command. The original
    decision above stands; only the placement of the bookkeeping changed, so a
    read API no longer writes or discards an error.
- D3. Decision: the Windows descendant test spawns the current test binary in a
  helper role, following
  `crates/rstest-bdd/tests/trybuild_macros/scoped_child.rs`, rather than
  depending on `cmd.exe`, PowerShell, or Git Bash being present. Rationale: the
  helper guarantees a real descendant and a known pid on every Windows runner,
  needs no shell quoting, and the role marker travels through `Command::env`,
  which the repository's environment policy allows for subprocess isolation.
  Date/Author: 2026-12-08, agent.
- D4. Decision: probe process death with three handwritten `kernel32` calls
  (`OpenProcess`, `WaitForSingleObject`, and an owned `CloseHandle` through
  `OwnedHandle`) behind one item-scoped `#[expect(unsafe_code)]`. Rationale:
  `std` cannot inspect a process this test did not spawn, and parsing
  `tasklist` output would depend on localized text. A new direct dependency
  (`windows-sys` or `windows`) would widen the manifest and lockfile for three
  calls. Date/Author: 2026-12-08, agent.
- D5. Decision: the suspended-child fix is adopted upstream rather than
  reimplemented, and no injected-failure test is added. Rationale: the coding
  plan forbids a production fault-injection API; the failure paths are inside
  `process-wrap`'s `wrap_child`, unreachable from a caller. The plan records
  the source evidence and uses the native Windows lane as compatibility
  evidence. Date/Author: 2026-12-08, agent.
- D6. Decision: implement the drain's failure bookkeeping as a free
  `record_drain(was_failing, io::Result<()>)` function in `bounded.rs` that
  folds an already-computed drain result into the warning state, rather than a
  generic helper that takes the drain as a closure. Rationale: an earlier
  always-`Ok` `no_drain` closure, used only to fill the non-Windows arm of a
  generic slot, tripped Clippy's `unnecessary_wraps` on Linux and was dead code
  on the Windows build, so the hosted Lint and Windows build-test lanes failed.
  Taking the result rather than a closure removes the shim entirely, and the
  caller runs the drain and the status query as separate statements so neither
  borrows the child while the other runs (a two-closure form failed to compile
  on Windows with "two closures require unique access to `*child`").
  `record_drain` warns once per failure transition and re-arms on the next
  success. The polling loop itself is the generic `wait_loop`, which the tests
  drive with a fake child on every platform. Date/Author: 2026-12-16, agent,
  after the hosted build-test lanes flagged it; revised 2026-12-17 to name the
  shipped construct.
  - Addendum 2026-12-17: the earlier `DrainState` type and its `step` method
    were the immediate fix for the Lint failure; the final shape is the free
    `record_drain` plus the generic `wait_loop`, which also gives the
    platform-independent test seam the re-review asked for.
  - Addendum 2026-12-30: the per-poll hooks are bundled into `Wait<D, P>`
    (`drain`, `poll`, `sleep`), so the loop takes few arguments and each hook
    still receives the child by `&mut` reborrow.
  - Addendum 2026-12-31: CodeRabbit's reply on the ordering-test thread asked
    for a controlled clock, not a longer deadline. The wait hooks are
    `Wait<D, P, N>` with an injectable `now` clock; `tests` pass a frozen
    clock for the ordering and exit tests and an advancing clock for the
    timeout test, so no test depends on wall-clock scheduling. The fixed
    examples are also joined by `proptest` properties over arbitrary
    drain-result sequences, asserting one warning per failing run with the
    flag equal to the last result for `record_drain`, and `Exited` with a
    drain before every poll for `wait_loop`.

- D7. Decision: the Windows fixture uses readiness files, retained owned
  process handles opened before the timeout, and a Drop cleanup backstop,
  following the issue coding plan's Phase 1 procedure, instead of the plan's
  earlier post-call pid parsing. Rationale: both hosted assessments found that
  parsing pids after the bounded call returns cannot establish that the fixture
  processes were alive before the timeout, and that reopening a pid for cleanup
  can terminate an unrelated process if Windows reuses it. An owned handle
  opened while the process is alive keeps that process's object valid after
  exit, so cleanup is never diverted by pid reuse, and a Drop guard ends a
  stranded fixture on every early return. The helper entry is ignored so an
  ordinary suite run skips it. Date/Author: 2026-12-31, agent, after the
  original-issue and ExecPlan completeness assessments at `590a5546e`.
  - Addendum 2026-12-31 (later): the follow-up assessment at `929fda344` kept
    the PID-reuse concern because the success leader could drop its descendant
    handle and the descendant could exit before the observer opened and armed
    its handle. Each helper now also publishes its Win32 creation stamp, and
    the observer opens an unarmed handle and arms it only after the stamp
    matches the published one, so a reused pid is rejected before cleanup is
    authorized. The readiness directory is created exclusively (`create_dir`,
    `AlreadyExists` retried with the next serial), and both the bounded call
    and the observer run on worker threads behind an independent outer bound
    (`CALL_OUTER_BOUND`, 35 s) so a hung runner under test fails the test.
  - Addendum 2026-12-31 (third round): both original-issue and ExecPlan
    follow-up assessments at `627b9eaa4` found no confirmed production defect
    and considered the separately requested dependency-bump-only run not
    indispensable. Their remaining corrections were documentation only:
    `TerminateProcess` ends the specified process and its threads, not its
    children; an owned handle arms `Drop` cleanup only after `open_verified`
    checks its creation stamp; and the Purpose paragraph now says upstream
    attempts, rather than guarantees, the suspended-child termination.
  - Disposition 2026-12-31: the coding plan asked for the successful-leader
    case to be run against the dependency bump alone to show the compatibility
    gap before the leader poll. That disposable run was not repeated; the gap
    is established by `process-wrap` 10.0.2's published `JobObjectChild::try_wait`
    (job-wide completion) and by the shipped Windows completion test, which
    asserts `Ok`, a success status, both streams, a descendant alive at return
    and an elapsed time within `DRAIN_RETURN_BOUND` (10 s) against a 30 s
    descendant. With the wrapper's job-wide completion, the call would return
    `TimedOut` after 20 s and the test fails on the first assertion. The
    wrapper's behaviour is unchanged by the harness, so the bump-alone state is
    the same wait-until-job-empty rule that test rejects.

## Outcomes & retrospective

Both review points are delivered. The Windows `build-test` lanes compile and run
`nested_cargo_tree_kill_windows` natively and are green, including the
successful-leader-with-lingering-descendant case. The cross-target
`cargo check --target x86_64-pc-windows-msvc` passed, as did the four
target/feature combinations for the drain refactor. `check-fmt`, `typecheck`,
`markdownlint`, and Clippy under `-D warnings` passed locally on the rebased
head, and every required hosted check is green.

Two gates did not reach a local verdict. `make test` was starved by the shared
compiler queue (issue 1039): preparations and `step_macros_compile` hit their
per-command or slow-timeout bounds while other agents saturated the pool;
hosted CI runs the same suite on a warm build and is green. The dependency
floor stayed at `process-wrap` 10.0.2 — the native rollback experiment
confirmed it is the version that terminates a suspended child, so no move was
needed.

`EP-M4`'s local `make test` and `EP-M5`'s merge remain open; the status is
`COMPLETE` for the implementation and both issue review points, with those two
delivery actions tracked in Progress and left to the merge.

## Context and orientation

The bounded runner lives in
`crates/rstest-bdd-harness/src/nested_cargo/bounded.rs`. It spawns through a
platform module selected by the `nested-cargo-process-tree` feature:

- `bounded/tree.rs` (feature on) wraps the command with `process-wrap`:
  `ProcessGroup::leader()` on Unix, `JobObject` on Windows. On timeout it calls
  `start_kill` on the wrapper, then polls until the leader is reaped within
  `REAP_BOUND`.
- `bounded/plain.rs` (feature off) kills the direct child only.

The feature is enabled by `crates/rstest-bdd-harness/Cargo.toml`'s self
dev-dependency, so the crate's own test targets always get the tree kill, while
fixtures that depend on the crate do not compile `process-wrap` inside their
timed builds.

`bounded.rs` waits by polling `Spawned::try_wait` every 50 ms until it returns
`Some(status)` or the bound expires. Output is drained concurrently by
`nested_cargo::drain::Drain`; after exit or kill it collects until EOF or a
fixed grace period (`DRAIN_GRACE`, 2 s). The grace period is what keeps a
lingering descendant from turning a success into a hang.

Tests live in `crates/rstest-bdd-harness/tests/`. The whole
`nested_cargo_env.rs` target is `#![cfg(unix)]`;
`nested_cargo_env/tree_kill.rs` is the Unix descendant proof. A Windows test
cannot be added to that target because the gate is crate-level, so it needs a
new integration test target.

The workspace lints and their exceptions are in `Cargo.toml`
(`[workspace.lints.clippy]`, `[workspace.lints.rust]`); the test-side exception
policy is in `clippy.toml` (`allow-expect-in-tests`, `allow-panic-in-tests`,
and the `disallowed-methods` list). The CI matrix is
`.github/workflows/ci.yml`; Windows lanes run `cargo test` (not nextest) by
design, with coverage enabled.

## Conformance basis

No Terms of Reference or technical-design revision exists for this change. The
governing artefacts inspected at `d170154dbfb81804` are:

- `AGENTS.md` (repository agent instructions, test and documentation policy).
- `docs/developers-guide.md` section "Shared nested-Cargo process support".
- `Cargo.toml` workspace lints and `clippy.toml`.
- `.github/workflows/ci.yml` Windows lanes.
- Issue 997 and pull request 996.

Named requirements:

- `REQ-WIN-DESCENDANT`: a native Windows test proves that the descendant of a
  timed-out nested command stops with its leader.
- `REQ-SUSPENDED-CLEANUP`: the adopted `process-wrap` version terminates a
  child left suspended when job assignment or thread resumption fails.
- `REQ-LEADER-COMPLETION`: a successful leader releases the bounded wait after
  the drain grace period even when a descendant still holds the pipes.
- `REQ-UNIX-UNCHANGED`: the existing Unix tests keep passing unmodified.

Trace links:

```plaintext
REQ-WIN-DESCENDANT -> EP-M3 -> tests/nested_cargo_tree_kill_windows.rs::run_bounded_kills_the_descendants_of_a_timed_out_child
REQ-SUSPENDED-CLEANUP -> EP-M2 -> process-wrap 10.0.2 wrap_child failure paths
REQ-LEADER-COMPLETION -> EP-M2, EP-M3 ->
  bounded/tree.rs::Spawned::try_wait,
  nested_cargo_env.rs success-path test (Unix),
  nested_cargo_tree_kill_windows.rs::run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant (Windows)
REQ-UNIX-UNCHANGED -> EP-M2, EP-M4 -> cargo nextest run -p rstest-bdd-harness --test nested_cargo_env
```

## Verification plan

### Abstract model

The bounded call has three observable states: *running* (leader alive),
*exited* (leader reaped with a status), and *killed* (bound expired, tree
signalled). Transitions: spawn → running; running → exited when the leader
exits; running → killed when the bound expires. Output collection is a separate
bounded transition that never waits on a descendant.

For the Windows tests, the model is two related processes, leader `L` and
descendant `D`, with `L` spawning `D` into `L`'s job. The timeout test drives
running → killed and then observes the liveness predicate for `L` and `D`. The
completion test drives running → exited while `D` still holds the inherited
pipes, and observes that the call returns `Ok` below the drain bound with `D`
still alive.

### Invariants and lemmas

- `INV-LEADER-COMPLETION`: for every successful spawn, if the leader exits with
  status `s` before the bound, the call returns `Ok` carrying `s`, even if a
  descendant still holds the pipe write ends. Established on Unix by the
  unchanged success-path test, and on Windows by
  `run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant`,
  which would report a timeout or exceed its elapsed bound if completion
  reverted to the wrapper's job-wide rule.
- `INV-TREE-KILL`: if the bound expires first, the call returns a
  `TimedOut` error and every process in the leader's group or job is
  terminated, provided the tree kill itself succeeds. The adapter's Linux and
  Windows implementation falls back to killing only the direct child when
  `start_kill` on the wrapper fails, because the safe wrapper reports the
  failure without naming a surviving tree; this limitation is documented at the
  fallback in `bounded/tree.rs`. Established by the Unix descendant test and
  the new Windows descendant test, whose negative control mutates the kill to
  the direct child alone and fails as expected.
- `INV-SUSPENDED-CLEANUP`: if `process-wrap` fails after creating the child
  suspended, it attempts to terminate that child before returning the error.
  The upstream code ignores an error from that termination call, so the
  guarantee holds when termination succeeds; the issue's coding plan and this
  plan record that upstream limit. This is an external behaviour of the adopted
  dependency; the plan records its source, the disposable native experiment at
  both failure boundaries, and the native Windows lane.
- `L-PROBE`: the Windows liveness probe reports "running" for the test process
  itself and "stopped" only after the handle signals. The test asserts the
  first half directly; the second is exercised by the two killed pids.

### Axioms (trusted, not verified here)

- `AXIOM-PW-JOB`: Windows assigns a child of a job member to the same job unless
  the child requests `CREATE_BREAKAWAY_FROM_JOB`. Source: Win32 job-object
  documentation and `process-wrap`'s job usage.
- `AXIOM-PW-CLEANUP`: `process-wrap` 10.0.2's `wrap_child` terminates the child
  on the `Unsupported`, job-creation, and resume failure paths. Source:
  `src/std/job_object.rs` at `v10.0.2`.
- `AXIOM-WIN32`: `OpenProcess(SYNCHRONIZE, ...)` fails with
  `ERROR_INVALID_PARAMETER` for an unassigned pid, and
  `WaitForSingleObject(handle, 0)` returns `WAIT_OBJECT_0` for an exited
  process and `WAIT_TIMEOUT` for a running one. Source: Win32 process and
  synchronization documentation.

### Methods per obligation

- Obligation: `INV-TREE-KILL` on Windows.
  Method: named integration test with process-level observation. Rationale: the
  property is about the operating system's job semantics, so only a native run
  is evidence; a unit test would be vacuous. Domain: one leader and one
  descendant, one timed-out call. Artefact:
  `crates/rstest-bdd-harness/tests/nested_cargo_tree_kill_windows.rs`. Evidence:
  `cargo test -p rstest-bdd-harness --test nested_cargo_tree_kill_windows` on
  the Windows lane passes only with a working job kill. The test would also
  pass on 9.1.1, because that version already terminated the job on timeout;
  its red condition is a broken tree kill, for example removing the `JobObject`
  wrapper or replacing the job kill with a leader-only kill. That mutation is
  the negative control and is rejected by the surviving-descendant assertion.
  Non-vacuity: the test asserts the probe reports the running test process as
  alive before trusting a "stopped" answer, and it observes both fixture
  processes through readiness files while the bounded call runs: it opens owned
  handles before the bound expires, confirms both handles are unsignalled, and
  requires the leader's readiness marker in the captured output, so a fixture
  that never started or exited early cannot pass.
- Obligation: `INV-SUSPENDED-CLEANUP`.
  Method: a disposable native experiment on vendored copies of both releases,
  plus source-level evidence in the shipped dependency. No injected-failure
  code exists in the product. Rationale: the injection belongs in throwaway
  copies of the published crates, which the issue's coding plan explicitly
  allows, while a production fault-injection API or a local Win32 spawn
  implementation stays excluded. Domain: the job-setup failure path in
  `JobObject::wrap_child`. Artefact: the throwaway experiment branch (deleted
  after use) and the native rollback evidence recorded above. Evidence: native
  Windows run 49127641740 — 9.1.1's child stayed running, 10.0.2's child
  stopped — and the pinned version with the Windows lanes passing. Non-vacuity:
  the experiment reports the child's own pid and polls it through an
  independent handle, so a child that never spawned would fail the pid parse
  rather than pass; the pre-fix 9.1.1 row is the negative control.
- Obligation: `INV-LEADER-COMPLETION`.
  Method: existing named Unix test, unmodified, plus a matching Windows test.
  Rationale: on Unix the current suite already rejects a regression, and
  keeping that test untouched makes the rejection independent of this change.
  On Windows the completion rule is the change under review and the only
  existing success-path test is Unix-gated, so it needs its own proof. Domain:
  a successful leader whose descendant holds both pipes for 30 s. Artefacts:
  `nested_cargo_env.rs::run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant`
  and
  `nested_cargo_tree_kill_windows.rs::run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant`.
  Evidence: each test fails if the call waits for the descendant, because each
  asserts the elapsed time is within `DRAIN_RETURN_BOUND` (10 s) while the
  descendant lives 30 s, so a mutant that raised the drain grace into the tens
  of seconds would fail. On Windows the test also requires the descendant to be
  alive at the moment the call returned, so it is not vacuous on a runner where
  the descendant died early; the test then ends that descendant itself.
  Non-vacuity: the Windows assertion `descendant_still_running` holds the
  precondition the case depends on, and would fail if the fixture never
  produced a live descendant.
- Obligation: `REQ-UNIX-UNCHANGED`.
  Method: the existing suite. Rationale: no Unix file changes, so a Unix
  failure is a genuine regression from the dependency bump and must block.
  Domain: the full `nested_cargo_env` target. Artefact: unchanged test files.
  Evidence: the focused command passes. Non-vacuity: the target contains
  20-plus tests, including the descendant and success-with-descendant cases.

### Formal verification decision

No model checking or formal proof is used. The change is a dependency bump and
an operating-system observation test; the only invariants are process-liveness
properties that a named integration test observes directly, and the existing
Unix behavioural tests already reject the plausible regressions. Bounded model
checking would model the adapter's three-state machine but would not establish
Windows job semantics, which is the risk this work addresses. Recorded in D2
and D5.

### Suggested BDD features

Not adopted. The harness test is a process-level integration test; a Gherkin
feature would restate the same steps without adding an executable path. The
existing repository BDD runner is not involved in this crate's test support.

## Plan of work

### `EP-M1` ExecPlan

Add this file under `docs/execplans/`. Commit it alone so the plan is a
rollback point. Acceptance: `make check-fmt` and `make markdownlint` pass on
the new file, and the commit's diff contains only the plan.

### `EP-M2` Dependency floor and leader-based completion

Change the workspace dependency in `Cargo.toml` to:

```toml
process-wrap = { version = "10.0.2", default-features = false, features = ["std", "process-group", "job-object"] }
```

Give it a comment that names the suspended-child cleanup as the reason for the
floor. Run `cargo update -p process-wrap --precise 10.0.2` and inspect the
lockfile diff.

In `crates/rstest-bdd-harness/src/nested_cargo/bounded/tree.rs`, make
`Spawned::try_wait` a pure query returning the leader's status from
`inner_mut().try_wait()`. Put the Windows job-notification bookkeeping in a
separate `#[cfg(windows)]` command, `drain_job_notifications`, that returns its
error; `wait_bounded` calls it under
`#[cfg(all(windows, feature = "nested-cargo-process-tree"))]` and logs a
failure rather than failing the command. Change the reap poll in
`Spawned::terminate` to poll the leader through `inner_mut()`. Document each
choice in the module and method docs, including the 10.0.2 completion change.
*(This instruction supersedes an earlier one that put the bookkeeping call
inside `Spawned::try_wait`; the split above is what shipped.)*

Acceptance: `cargo nextest run -p rstest-bdd-harness --test nested_cargo_env`
passes with the Unix tests unchanged, and
`cargo check -p rstest-bdd-harness --all-targets --target x86_64-pc-windows-msvc`
passes.

### `EP-M3` Windows descendant and completion tests

Add `crates/rstest-bdd-harness/tests/nested_cargo_tree_kill_windows.rs` gated
`#![cfg(windows)]`. It re-executes the current test binary with
`--exact <helper> --ignored --nocapture` and a role marker in its environment.
The helper entry is a `#[test]` that is ignored in an ordinary run. Each role
publishes its pid and Win32 creation stamp to a fresh, exclusively created
readiness directory, and the leader waits for the descendant's identity before
printing its ready marker; it then either waits for the descendant or exits
without waiting, according to the role.

Two outer tests use it, each running the bounded call and an observer thread
behind an independent outer bound:

- `run_bounded_kills_the_descendants_of_a_timed_out_child` runs the waiting
  role through `run_bounded_with_timeout` with a 20 s bound. The observer opens
  owned handles for the leader and descendant while the call runs, verifies
  each creation stamp against the published identity (so a reused pid is never
  armed for cleanup), and confirms both are alive before the timeout. The test
  requires a `TimedOut` error, the ready marker, and both retained handles to
  signal under one 10 s deadline.
- `run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant`
  runs the exiting role with the same bound, requires `Ok` with a success
  status and the output written before the exit, requires the call to return
  within `DRAIN_RETURN_BOUND` (10 s, versus the 30 s descendant lifetime and
  the 2 s `DRAIN_GRACE`), and requires the descendant to still be running at
  that moment. It then ends that descendant itself through the retained handle,
  so a failing assertion leaves no long process on the runner.

Both use a handwritten Win32 probe, first validated against the running test
process for liveness; the shell-less design is required because the runner may
not provide a shell with the right quoting. The probe keeps its `unsafe`
confined to `nested_cargo_tree_kill_windows/probe.rs`; readiness files and
observers live in `nested_cargo_tree_kill_windows/fixture.rs`, and the
worker-thread bounds in `nested_cargo_tree_kill_windows/call.rs`.

Acceptance: the cross-target check builds the new target; the native Windows
lane runs both tests and passes. Before that lane exists, no local claim is
made.

### `EP-M4` Documentation and full gates

Add a subsection under "Shared nested-Cargo process support" in
`docs/developers-guide.md` covering Windows job ownership, the leader-based
completion rule, the drain grace period as a separate guarantee, and the
`process-wrap` version floor with the suspended-child cleanup. Run the full
gates in order: `make check-fmt`, `make lint`, `make test` (long-running;
`make test` may need its documented second attempt). Run
`make update-fixture-lockfiles` and keep only intended changes. Request
`coderabbit review --agent` and clear every concern before opening the pull
request.

### `EP-M5` Delivery

Push over SSH, open a draft pull request whose title carries `(#997)` and whose
body states `Closes #997` and includes a `## References` section with the Lody
session link. Watch the Windows lane; adjust only if its log shows the test did
not run or failed. Then shepherd the pull request to equilibrium and merge.

## Milestones and plateaus

- `EP-M1` — plan only.
  Requirements: none; delivery bookkeeping. Acceptance evidence: a commit whose
  diff is the plan file. Conformance check: no code or configuration touched.
  Recovery: revert the commit. Remaining gaps: implementation. Compatibility
  decision: none.
- `EP-M2` — dependency and adapter completion rule.
  Requirements: `REQ-SUSPENDED-CLEANUP`, `REQ-LEADER-COMPLETION`,
  `REQ-UNIX-UNCHANGED`. Acceptance evidence: focused Unix suite green; Windows
  cross-check green. Conformance check: only `Cargo.toml`, the lockfile, and
  `bounded/tree.rs` change; public API unchanged; no new trust boundary.
  Recovery: `git revert` the commit; the adapter change and bump are one unit.
  Remaining gaps: native Windows proof. Compatibility decision: none; the crate
  is pre-1.0 and the dependency is private to an opt-in feature.
- `EP-M3` — Windows proof.
  Requirements: `REQ-WIN-DESCENDANT`. Acceptance evidence: Windows CI lane runs
  the new target and passes. Conformance check: Unix test files untouched; the
  probe is confined to the test target; the lint exception is item-scoped.
  Recovery: revert the new file if the lane proves the approach wrong; the
  dependency and adapter change remain valid on their own. Remaining gaps: none
  for the descendant point. Compatibility decision: none.
- `EP-M4` — documentation and gates.
  Requirements: all, as re-verified evidence. Acceptance evidence: gate logs
  with revision anchors; CodeRabbit concerns closed. Conformance check:
  developers' guide matches the implementation; no stale claims; spelling and
  Markdown gates pass. Recovery: revert documentation separately from code.
  Remaining gaps: delivery. Compatibility decision: none.
- `EP-M5` — delivery.
  Requirements: delivery acceptance. Acceptance evidence: merged pull request
  and green required checks. Conformance check: PR body links the issue, plan,
  and session. Recovery: reopen or stack a follow-up if a required check
  regresses. Remaining gaps: none.

## Concrete steps

Working directory: the worktree root.

```plaintext
Focused red/green (Linux):
  cargo nextest run -p rstest-bdd-harness --test nested_cargo_env
  cargo check -p rstest-bdd-harness --all-targets --target x86_64-pc-windows-msvc

Gates, in order:
  make check-fmt
  make lint
  make test

Markdown-only checks for this plan and the guide:
  make markdownlint
  make spelling
```

Windows-native evidence comes from the pull request's `build-test` Windows
lanes; this host cannot run them.

## Validation and acceptance

Acceptance is behavioural. On Windows, running
`cargo test -p rstest-bdd-harness --test nested_cargo_tree_kill_windows` prints
two passing tests: `run_bounded_kills_the_descendants_of_a_timed_out_child`,
which fails if either the leader or the descendant is still alive ten seconds
after the timed-out call returns, and
`run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant`,
which fails if a successful leader is reported as a timeout or the call waits
for its descendant. On Linux,
`cargo nextest run -p rstest-bdd-harness --test nested_cargo_env` prints a
passing summary showing the same test count as before the change. The workspace
pins `process-wrap` 10.0.2 in `Cargo.toml` and `Cargo.lock`.

## Idempotence and recovery

Every step is re-runnable. `cargo update -p process-wrap --precise 10.0.2` is
idempotent. The new Windows tests create no tracked files and end their own
descendants. A failed gate is retried only after reading its log; the shared
compile queue is a queue, not a failure. If the dependency bump proves wrong on
Windows, revert `EP-M2` as one commit, keep the plan and document the failing
case in `Surprises & discoveries`.

## Artefacts and notes

Reconnaissance at `d170154dbfb81804`:

```plaintext
$ grep -A2 'name = "process-wrap"' Cargo.lock
name = "process-wrap"
version = "9.1.1"

$ grep -rln 'name = "process-wrap"' --include=Cargo.lock .
Cargo.lock
```

Upstream evidence:

```plaintext
process-wrap v9.1.1 src/std/job_object.rs wrap_child:
    let job_port = make_job_object(handle, false)?;     // error returns, child stays suspended
    if !create_suspended { resume_threads(handle)?; }   // error returns, child stays suspended

process-wrap v10.0.2 src/std/job_object.rs wrap_child:
    None => { terminate_child(&mut *inner); return Err(...) }
    Err(error) => { terminate_child(&mut *inner); return Err(error) }
    if let Err(error) = resume_threads(handle) {
        let _ = job_port.job.terminate(1);
        terminate_child(&mut *inner);
        return Err(error);
    }
```

Implementation evidence, all at revision `60de7c8d` unless stated:

```plaintext
$ cargo check -p rstest-bdd-harness --all-targets --target x86_64-pc-windows-msvc
    Finished `dev` profile [optimized] target(s) in 36m 03s
EXIT=0
2026-12-08T19:31:12Z .. 2026-12-08T20:07:16Z

$ cargo nextest run -p rstest-bdd-harness --test nested_cargo_env
     Summary [1668.065s] 22 tests run: 22 passed, 0 skipped
    PASS run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant [4.064s]
    PASS tree_kill::run_bounded_kills_the_descendants_of_a_timed_out_child [0.756s]
EXIT=0

$ make check-fmt
152 files left unchanged.
EXIT=0

$ make markdownlint
Summary: 0 error(s)
EXIT=0
```

The cross-check log recorded different `git diff` hashes at start and end. The
only change in that window was `git add` of the documentation for a Markdown
gate: no tracked file's bytes changed, and the compiled revision is identical
at both ends (`REV_START = REV_END = 60de7c8d`). The Windows check also
compiled the new integration target, as its `build-limits` slot requests for
`nested_cargo_tree_kill_windows` show.

The global compiler pool was saturated for most of this work (several hundred
to over eight hundred queued requests). Two runs were stopped at their
background limits while still queued; both resumed from cached artefacts. That
is queue behaviour, not a gate failure.

### Native rollback experiment (disposable)

The coding plan asked for the spawn rollback to be reproduced with controlled
failure injection on native Windows. It was, on a throwaway branch that never
touched the pull request's patch. Vendored copies of the published
`process-wrap` 9.1.1 and 10.0.2 sources (cloned from their release tags) had a
test I/O error injected at the `make_job_object` boundary inside
`JobObject::wrap_child`; the error carries the pid of the already-spawned
suspended child, which an independent Win32 handle observer then polls. The
experiment lived in a standalone crate so CI compiled only the two copies. Run
`49127641740` on `windows-latest`:

```plaintext
running 2 tests
test version_10_stops_the_child_after_the_injected_failure ...
  10.0.2 error: rstest-bdd injected job-setup failure pid=6776
  RESULT version=10.0.2 pid=6776 stopped=true after=14.9999966s
test version_9_leaves_the_suspended_child_running ...
  9.1.1 error: rstest-bdd injected job-setup failure pid=8920
  RESULT version=9.1.1 pid=8920 stopped=false after=0ns
  9.1.1 cleanup of pid 8920: Ok(true)
test result: ok. 2 passed; 0 failed; 0 ignored
```

So 9.1.1 leaves the suspended child running and 10.0.2 terminates it within a
generous outer deadline, which is the compatibility gap and the rollback
evidence the plan required. The injector never enters the workspace patch: the
experiment branch and its vendored copies were deleted after the run, and the
test that ships in this pull request uses the unmodified published crate.

A first attempt injected at the top of `wrap_child`, before 10.0.2's own
cleanup, so both versions leaked; its runs were cancelled by the job cap
because the leaked child held the runner's stdout pipe. That is recorded here
because it is the reason the injection point is the job-setup boundary rather
than the wrapper entry.

### Extended validation (disposable, 2026-12-31)

A second throwaway branch repeated the experiment with an environment-selected
boundary, and added the direct-child-only negative control and the feature-off
checks the coding plan asked for. It ran on `windows-latest` and
`ubuntu-latest` (run `53011147861`, toolchain `nightly-2026-12-03`) and was
deleted after recording the result:

```plaintext
running 4 tests
test version_10_stops_the_child_after_job_setup_failure ...
  RESULT boundary=job-setup version=10.0.2 pid=8280 stopped=true elapsed_ms=0
test version_10_stops_the_child_after_resume_failure ...
  RESULT boundary=resume version=10.0.2 pid=5556 stopped=true elapsed_ms=0
test version_9_leaves_the_suspended_child_running_on_job_setup_failure ...
  RESULT boundary=job-setup version=9.1.1 pid=1416 stopped=false elapsed_ms=15000
test version_9_leaves_the_suspended_child_running_on_resume_failure ...
  RESULT boundary=resume version=9.1.1 pid=7608 stopped=false elapsed_ms=15005
test result: ok. 4 passed; 0 failed

positive control (unmodified head):
  test result: ok. 3 passed; 0 failed; finished in 20.07s

negative control (tree kill reduced to the direct child):
  the timed-out tree must stop both processes; still running: [3388]
  test result: FAILED. 0 passed; 1 failed; 2 filtered out
  RESULT negative-control failed-as-expected exit=101

feature-off:
  RESULT feature-off linux check=ok process-wrap=absent; positive-probe=present
  RESULT feature-off windows check=ok process-wrap=absent; positive-probe=present
```

The resume-boundary injection fails inside `resume_threads` after job
assignment succeeded, leaving the child suspended; the job-setup injection
fails inside `make_job_object`. The 9.1.1 tests require the child to survive
the 15 s observation window and then end it through an owned handle, so the run
strands nothing; the 10.0.2 tests require it to stop. The negative control
changed `if self.0.start_kill().is_err() {` to
`if self.0.inner_mut().start_kill().is_err() {` in `bounded/tree.rs` and
reverted it before the job ended. The feature-off checks ran
`cargo check --locked -p rstest-bdd-harness --no-default-features --lib` and
`cargo tree --locked -p rstest-bdd-harness --no-default-features -e normal`,
with a `--features nested-cargo-process-tree` positive probe so an empty graph
cannot pass silently. None of this instrumentation enters the pull request; the
throwaway branch and worktree were deleted, and the shipped test uses the
unmodified published crate.

## Interfaces and dependencies

No public Rust interface changes. The bounded API stays
`run_bounded(&mut Command) -> io::Result<Output>` and
`run_bounded_with_timeout(&mut Command, Duration) -> io::Result<Output>`.

Authorized dependency: `process-wrap` from 9.1.1 to 10.0.2, caret requirement
`"10.0.2"`, `default-features = false`, features `std`, `process-group`,
`job-object`, development scope through the harness's opt-in feature. No new
direct dependency.

The test helper uses only `std` plus the three `kernel32` entry points declared
inside the test file. Reuse policy: the Win32 probe stays private to
`nested_cargo_tree_kill_windows.rs`; if a second Windows test needs process
liveness, promote it then, not speculatively.

## Revision note

- 2026-12-08: initial draft, written after reconnaissance and before
  implementation. No prior revision exists.
- 2026-12-11: recorded the implementation, focused-suite, cross-target, and
  lint evidence gathered at `d77608da`, and the first CI result (Windows
  default-features lane green; strict lane failed in `Setup Rust` with exit
  code 127, the known infrastructure flake).
- 2026-12-12: recorded the rebase onto `origin/main` `28206df23` (28 commits,
  including #1043 and #889). The approved scope, obligations, milestone order,
  and remaining work are unchanged; only the base and head moved. All gates are
  re-run on the rebased head.
- 2026-12-13 (later): split the Windows notification bookkeeping out of the
  completion query into `Spawned::drain_job_notifications`, called by
  `wait_bounded`, which now decides that a bookkeeping failure is a logged
  warning rather than a command failure. The guide names both Windows tests.
- 2026-12-13: added the Windows completion test to `EP-M3` after CodeRabbit's
  "Testing (Overall)" pre-merge check found the Windows completion rule
  unguarded, and corrected the Progress section's stale pre-rebase commit
  hashes and pending claims. No requirement or obligation changed; the new test
  discharges `INV-LEADER-COMPLETION` on Windows rather than leaving it to the
  Unix-only test.
- 2026-12-16: rebased onto `origin/main`, and after the hosted build-test lanes
  failed, replaced the `drain_step`/`no_drain` pair with a `DrainState` type
  gated to the builds that read it (decision D6). The change removes an
  always-`Ok` shim that tripped Clippy's `unnecessary_wraps` on Linux and was
  dead code on Windows; no guarantee or test intent changed.
- 2026-12-17: after further hosted-lane and re-review rounds, the construct is
  the free `record_drain` plus the generic `wait_loop` (decision D6 revised).
  The `PidMarker` enum closed the `parse_pid` string argument, the
  parse-failure messages use `concat!`, and the drain tests drive `wait_loop`
  with a fake child (Exited, TimedOut, Failed, and drain-before-each-poll)
  instead of asserting on a local constant. Hosted CI is green on `18e5ed98d`
  with all five required checks. `EP-M4` and `EP-M5` remain open.
- 2026-12-30: rebased onto `origin/main` `1bf8d5eab` and force-pushed as
  `1bc6b2516`; the hooks are bundled in `Wait<D, P>` and the ordering test no
  longer depends on scheduling. Hosted CI is green on `1bc6b2516`; local
  `check-fmt`, `typecheck`, and `lint` pass, and `make test` is host-bound at
  the preparation bound as recorded in Progress. `EP-M4` and `EP-M5` remain
  open.
- 2026-12-31: addressed CodeRabbit's two pre-merge warnings on `1bc6b2516` by
  adding `proptest` properties to `drain_tests.rs` and refreshing this plan. No
  requirement, invariant, or milestone changed.
- 2026-12-31 (later): recorded the extended native validation (resume-boundary
  injection, direct-child-only negative control, feature-off checks on Windows
  and Linux) in Progress and "Extended validation"; no implementation or
  milestone changed.
- 2026-12-31 (later still): after both hosted assessments at `590a5546e`, added
  the readiness-file and retained-handle fixture protocol, Drop cleanup
  backstop, ignored helper entry and 45 s fixture lifetime (decision D7),
  qualified `INV-TREE-KILL` and `INV-SUSPENDED-CLEANUP`, and recorded the
  tolerance overrun disposition and the bump-alone negative check disposition.
  No requirement or milestone changed; `EP-M4` and `EP-M5` remain open.
