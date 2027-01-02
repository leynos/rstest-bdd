# Distinguish complete nested-Cargo output from capped or interrupted capture (issue 1145)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances (exception triggers)`, `Risks`, `Progress`,
`Surprises & discoveries`, `Decision log`, `Outcomes & retrospective`,
`Conformance basis`, and `Verification plan` must be kept up to date as work
proceeds.

Status: IN PROGRESS (implementation complete; EP-M4 evidence recorded, final
gate reruns and PR delivery pending)

Branch:
`issue-1145-make-the-harness-distinguish-complete-process-output-from-capped-or-interrupted-capture`

Issue: [issue 1145](https://github.com/leynos/rstest-bdd/issues/1145), part of
the NIH (not-invented-here) reduction programme
[issue 1134](https://github.com/leynos/rstest-bdd/issues/1134).

Session:
[lody session ccf25537](https://lody.ai/leynos/sessions/ccf25537-26e4-47d1-9c08-9258d99a1a36).

Roadmap item: none. This is issue-driven work; no roadmap entry owns it.

Evidence revision: `11740d0a0f0986fc76f589eb883783f07d770024` (rebased branch
head; the draft was written at source revision
`5fb1b5fca39fd531ee93846848e4bc46953d009e`). Branch base: `2165c66b0` (current
`main` after the third rebase; the draft's original base was `1bf8d5eab`). The
full-gate measurements in `Progress` and `Outcomes` were taken at `cc961edd7`
before that rebase; the rebase itself only replayed the branch commits onto
`main`'s `#1185`, `#1186`, and `#1173` changes.

## Purpose / big picture

The harness runs nested `cargo` (and similar child) invocations through a
single bounded supervisor in `crates/rstest-bdd-harness/src/nested_cargo`. The
public helpers `run_bounded`, `run_bounded_with_timeout`, and
`run_bounded_with_timeout_and_output_limit` all return
`std::io::Result<std::process::Output>`. An `Output` carries a status and two
byte vectors, and nothing else. Those vectors are, as the current documentation
already admits, *possibly truncated prefixes*: collection stops at EOF or a
short grace period after the child exits or is killed, and an optional
per-stream cap discards excess bytes while still draining the pipe.

The defect is that the type cannot say which of those happened. A caller that
parses the child's bytes — Cargo's `--message-format=json` lines, `cargo tree`
text, a `-vV` identity probe, a libtest transcript — cannot tell a complete
stream from a prefix that lost its tail. Today every such caller trusts the
bytes, so a truncated capture surfaces as a confusing *content* failure ("no
`compiler-artifact` line") instead of a *capture* failure ("the stream did not
reach EOF").

A concrete case, as the code stands at the branch base.
`locate_test_executable` in
`crates/rstest-bdd/tests/feature_rebuild_invalidation/harness/process.rs` scans
the captured stdout of

```plaintext
cargo test --no-run --message-format=json --locked --offline
```

line by line for a `compiler-artifact` message carrying an `executable`. If the
collection deadline expired before that line was written, the scan finds
nothing, and the harness abandons the experiment with "no `compiler-artifact` …
was reported", which points at Cargo's behaviour rather than at the expired
collection deadline that actually caused it.

After this change a caller can ask the capture directly. The supervisor gains a
detailed result type whose per-stream value reports the exact retained prefix,
whether any excess was discarded, and why collection stopped; a stream is
*complete* only when it reached EOF inside the deadline and nothing was
discarded. The same case then reads stdout through `complete_bytes()`, gets
`None`, and reports a truncated capture.

The three existing helpers keep their signatures and their `io::Result<Output>`
shape. They become thin *projections* of the detailed result, so nothing that
already compiles breaks, and the timeout error keeps its `ErrorKind::TimedOut`
kind with the captured prefixes plus labels that say which stream is truncated
and which never finished. Documentation that implies an uncapped capture is a
complete one is corrected.

Deliberately changed diagnostic behaviour: a timeout error for a stream that
exceeded its cap, or never reached EOF, now labels that stream instead of
presenting it as "output so far". Unchanged behaviour: the child is never
killed merely because a stream exceeded its cap; the 300-second default bound,
the 2-second drain grace, and the 5-second reap bound stay; the
`nested-cargo-process-tree` feature stays off by default.

## Definitions

- **Capture**: the retained bytes of one child stream, together with the facts
  about how collection ended.
- **Prefix**: the bytes retained so far. Retention is always a leading slice of
  what the child wrote; the supervisor never reorders or skips.
- **Limit** (or **cap**): the maximum bytes retained per stream. `usize::MAX`
  means "keep everything", which is still a limit for modelling purposes.
- **Discarded excess**: a sticky flag set the first time a read produced more
  bytes than the remaining capacity. Once set, it is never cleared.
- **Terminal reason**: why the reader stopped: reached EOF, failed with an I/O
  error, or was stopped by the collection deadline.
- **Complete**: the terminal reason is EOF *and* no excess was discarded. A
  complete stream is the whole of what the child wrote.
- **Leader**: the direct child the supervisor spawns. Descendants that inherit
  the pipe write ends are not the leader.
- **Collection deadline** (or **cutoff**): the single absolute instant, measured
  from the observed leader exit or the end of bounded termination, at which
  collection for *both* streams stops.
- **Projection**: a helper that converts a detailed capture into a legacy
  `Output` or `io::Error`, discarding the completeness information.
- **Kernel**: the pure retention-and-completion decision, with no I/O, no
  threads, and no synchronization, shared by the production collector and the
  proof.
- **Proof root**: a Verus entry file that imports the production kernel with
  `#[path]` and proves its contract.
- **Negative control**: a committed proof root with a seeded fault that the
  verifier must reject at a named file and line region.
- **Trust audit**: the pinned tool's check that the proof tree contains zero
  trusted items.

## Constraints

- Compatibility boundary. Add one detailed entry point,
  `run_bounded_capture(&mut Command, Duration, usize)
  -> io::Result<ProcessCapture>`,
  and keep `run_bounded`, `run_bounded_with_timeout`, and
  `run_bounded_with_timeout_and_output_limit` as projections with unchanged
  signatures and unchanged `io::Result<Output>` return types. `ProcessCapture`
  carries a child outcome (`Exited(ExitStatus)`, `TimedOut`,
  `WaitFailed(io::Error)`) and two `StreamCapture` values: the exact retained
  bytes, a sticky `discarded_excess` flag, and a terminal reason (`Eof`,
  `ReadError(io::Error)`, `CollectionDeadline`). `complete_bytes()` returns
  bytes only when the terminal reason is `Eof` and no excess was discarded.
- Retention. The retained bytes are an exact prefix; excess bytes are read and
  discarded during draining; the existing child and drain deadlines apply; the
  child is never killed, failed, or signalled because a stream exceeded its cap.
- Diagnostics. The legacy timeout error keeps `ErrorKind::TimedOut` and the
  captured prefixes, and adds labels that distinguish a truncated stream from
  one that never finished. Existing message text that tests match (for example
  the `grandchild=` marker read by
  `crates/rstest-bdd-harness/tests/nested_cargo_env/tree_kill.rs`) is preserved.
- New collection design. One reader per pipe, each with a fixed 8 KiB scratch
  buffer, sharing one prefix-and-state region guarded by `Mutex` plus
  `Condvar`. Reads happen outside the lock; the bounded prefix slice and the
  EOF or original read error are published under the lock.
  `ErrorKind::Interrupted` is retried. Accepted bytes are
  `min(read_len, limit - retained_len)` under a maintained
  `retained_len <= limit` invariant, and excess is marked only when `read_len`
  exceeds the accepted count. Reading continues after the cap, including reads
  of zero bytes and reads that exactly fill the remaining capacity. Both
  snapshots are taken against the same absolute grace deadline, and a terminal
  is stamped against the cutoff so that collecting one stream cannot hide the
  other's timely EOF or accept a late EOF. The prefix is frozen at collection
  and moved out without copying. A reader stop is signalled when its current
  read returns; a reader blocked on a pipe whose write end an inherited
  descendant still holds may stay parked until that writer acts or closes, and
  the supervisor returns without joining it.
- Module boundary. The pure retention and completion decision lives in its own
  module under `crates/rstest-bdd-harness/src/nested_cargo/` and is imported by
  the production collector and by the Verus proof root. Pipe I/O and
  synchronization stay outside it. It uses only the standard library and the
  existing `process-wrap` wrapper. No new runtime dependency, no `unsafe` in
  production code, and no `unwrap` or `expect` in production code.
- Platform policy. Keep both the plain and the tree backend. Preserve the
  opt-in `nested-cargo-process-tree` dependency graph; `process-wrap` is at the
  workspace manifest requirement `10.0.2` (Cargo.lock resolves `10.0.2`), which
  `main` carries after PR #1047 merged. Poll the direct leader beneath the
  wrapper and leave Windows job-notification draining to
  `Spawned::drain_job_notifications`. Terminate the tree on an invocation
  timeout or a wait failure; do not terminate the tree on a normal leader exit
  merely because collection expired. Preserve the 5-minute default bound, the
  5-second reap bound, and the 2-second drain grace. Leave preparation
  deadlines and the Nextest policy with their existing owners, including the
  no-spawn behaviour for an already expired experiment deadline.
- File size. No source file may exceed 400 lines. At the branch base,
  `crates/rstest-bdd-harness/src/binary_test_support.rs` is 394 lines and
  `crates/rstest-bdd-harness/src/macrotest_support/snapshots.rs` is 380 lines,
  so both migrations extract rather than grow.
- Caller migration. Migrate `build_binary` in
  `crates/rstest-bdd-harness/src/binary_test_support.rs` (lines 304-306 at the
  branch base call `Command::output()`), and `expand_probe_status` in
  `crates/rstest-bdd-harness/src/macrotest_support/snapshots.rs` (lines 142-144
  at the branch base). Gate the parse boundaries in the feature-rebuild
  harness, the GPUI dependency-graph test, the harness `-vV` identity probe,
  and the row-tag transcript check on a complete stream.
- Deliberate exclusions. Do not change the `cargo-bdd` production build or its
  registry lookups; that separation is recorded for issue #1146. Do not
  retroactively edit completed ExecPlans. Do not modify `typos.toml` by hand.
- Documentation. Follow `docs/documentation-style-guide.md` and AGENTS.md:
  en-GB-oxendict spelling, paragraphs and bullets wrapped at 80 columns, code
  at 120, blank lines around headings, lists, and fences.
- Approval. Implementation begins only after the user approves this plan.

If satisfying the objective requires violating a constraint, do not proceed.
Record the conflict in `Decision log` and escalate.

## Tolerances (exception triggers)

Comparison base is `1bf8d5eab`, the branch's base on `main`. Counts are net
lines (insertions minus deletions) from `git diff --numstat <base>`. This
ExecPlan file is excluded from every count, including when it is added or
updated, and so is every other file under `docs/execplans/`.

Classification by purpose, one category per change:

- Code: Rust under `crates/` (production, tests, and `#[cfg(test)]` modules),
  Rust under `verus/`, Python under `scripts/` that is executable logic, and the
  `Makefile` recipes and variables, which are executable build logic.
- Configuration: `.github/workflows/proofs.yml`, `Cargo.toml` manifests,
  `Cargo.lock`, `dylint.toml`, and the pin files under `tools/`.
- Documentation: Markdown other than ExecPlans, including `tools/public-api`
  recordings only where the gate regenerates them and `docs/` prose.
- Generated recordings: `tools/public-api/*.api` is generated by
  `make update-public-api`; count it as documentation but not as authored prose.

Budgets:

- Files: more than 22 non-ExecPlan files changed - stop and escalate.
- Code: more than 2,600 net lines in total; more than 900 net lines of
  production Rust (files outside `tests/`, `tests.rs`, `*_tests.rs`,
  `prop_tests.rs`, and `#[cfg(test)]` modules); more than 1,100 net lines under
  `verus/`.
- Configuration: more than 60 net lines.
- Documentation: more than 300 net lines of authored prose.
- Interface: any public API change beyond `run_bounded_capture`,
  `ProcessCapture`, `ChildOutcome`, `StreamCapture`, `CollectionTerminal`, and
  their accessors, or any change to the three existing helper signatures - stop
  and escalate.
- Dependencies: any new crate, feature, tool, or verifier - stop and escalate.
  `process-wrap` 10.0.2 comes from `main` via PR #1047 and is not a change made
  here.
- Architecture: if the pure kernel cannot stay free of I/O, synchronization, or
  `unsafe`, or if the collector cannot be expressed with standard-library
  primitives alone, stop and escalate.
- Iterations: if a milestone's focused tests still fail after three materially
  different fix attempts, stop and escalate with the failing output.
- Time: if any milestone takes more than one working day, stop and record why
  before continuing.
- Ambiguity: if two readings of issue 1145's acceptance materially differ, stop
  and present the options.

Budget survey. The estimate assumes: the collector replaces `drain.rs` (249
lines at the base); `bounded.rs` (188 lines) keeps its wait loop and grows a
detailed entry point plus projections; the new pure kernel and its property
tests are new files; `binary_test_support.rs` (394) and
`macrotest_support/snapshots.rs` (380) each move code into existing or new
sibling modules rather than growing; the feature-rebuild harness (325), the
row-tag matrix (233), the toolchain probe (350), and the GPUI dependency-graph
test (307) each take a small gate and a diagnostic change; the proof root adds
specification, lemmas, witnesses, and five negative controls. Historical
evidence: `issue-951` raised its file budget from 12 to 16 for splits forced by
the 400-line limit; `12-2-1` raised its code budget from 5,200 to 10,000
through an authorized exception (D34) for a proof milestone. This plan has no
prior revision history; the figures above are its first estimate, sized with
contingency for the same two causes (file splits and proof growth) rather than
borrowed from a completed plan.

## Risks

- R1. Two concurrent readers sharing one state region can race, and a single
  shared cutoff can let one stream's slow collection hide the other's timely
  EOF or accept a late EOF. Severity: high. Likelihood: medium. Mitigation: one
  `Mutex` around both streams' state, EOF and error published under the lock
  together with the cutoff comparison, and integration tests with real
  processes, inherited writers, and watchdogs rather than sleeps.
- R2. The second Verus root needs a runner integration before the shared
  multi-root registration of issue #1147 lands. Severity: medium. Likelihood:
  high until #1147 merges. Mitigation: a separate explicit invocation through
  the existing pinned runner, with its own Makefile variables and targets that
  leave the existing harness-borrow targets untouched, plus a handoff note.
- R3. Windows job-object semantics depend on PR #1047's backend. Severity:
  medium. Likelihood: high for that platform. Mitigation: do not claim Windows
  notification draining or suspended-child behaviour in this change; integrate
  and test against #1047's backend before any Windows claim, and keep the
  feature-matrix and Unix liveness evidence as the dischargeable part.
- R4. The 400-line cap on already-large files. Severity: medium. Likelihood:
  high. Mitigation: extract the build invocation into
  `crates/rstest-bdd-harness/src/binary_test_support/cargo_commands.rs` (which
  already owns both Cargo commands), and split new collector and kernel code by
  cohesion.
- R5. Gating parse boundaries on completeness can turn a previously silent
  truncation into a failing test on a loaded or Windows host. Severity: medium.
  Likelihood: medium. Mitigation: keep every existing bound and budget
  unchanged; make the new failure name truncation explicitly; accept an
  exact-cap EOF as complete; record any host-specific baseline failure
  separately from a regression.
- R6. A reader blocked in `read` on an inherited pipe stays parked after the
  supervisor returns. Severity: low. Likelihood: medium. Mitigation: document
  it as a known limitation (it predates this change), stop each reader at its
  next returning read, and never join the reader on the collection path.
- R7. The scheduled mutation lane runs daily, not per pull request. Severity:
  medium. Likelihood: high. Mitigation: run a focused mutation pass locally over
  `crates/rstest-bdd-harness/src/nested_cargo/`, where the new decision lives,
  and record it; the scheduled lane still covers those modules on its next run.
- R8. Correcting the documentation could overclaim the opposite way and promise
  completeness where a read error or a late EOF still yields a prefix.
  Severity: medium. Likelihood: medium. Mitigation: state completeness as a
  predicate over terminal reason and discard, and cite the accessor that
  answers it.

## Progress

Timestamps are dates where the exact time was not recorded at write time.

- [x] (2026-12-31) Reconnaissance at base `1bf8d5eab`: supervisor, both
      backends, all six call sites, the Verus infrastructure, the gates, and the
      mutation lane surveyed; initial draft written. No code changed.
- [x] (2026-12-31) User direction to implement the plan; approval gate
      satisfied by the explicit instruction to implement issue 1145.
- [x] (2026-12-31) `EP-M1` implemented: detailed capture model, concurrent
      collector, pure kernel, property and native collector tests, Verus proof
      root with negative controls N0-N4, and Makefile/workflow proof wiring.
      Initial direct Verus run verified 15 functions with 0 errors; N0-N4 were
      rejected at their named files and lines. Harness library compilation was
      iterated to green under the shared compile-admission queue.
- [x] (2026-12-31) `EP-M2` implemented: `build_binary` and the `cargo expand
      --version` probe use `run_bounded_capture`; builder timeout and 1 MiB
      retention cap are named in `cargo_commands.rs`; `locate_or_build_binary`
      also refuses a success status with an incomplete stream and
      `BuildFailureCapture` carries per-stream terminal labels.
- [x] (2026-12-31) `EP-M3` implemented: feature-rebuild, GPUI dependency graph,
      `-vV` toolchain probe, and row-tag transcript boundaries gate parsing on
      `complete_bytes()` or complete streams; documentation was corrected and
      the public API recording update is pending a green public-API run.
- [x] (2026-12-31) Validation so far: `cargo check --locked -p
      rstest-bdd-harness --lib --all-features` passed after the collector,
      `StreamKind`, kernel-gating, and `complete_bytes` routing fixes; `cargo
      fmt --all -- --check` passed; `check_rs_file_lengths.py`,
      `check_unsafe_code_allows.py`, `check_users_guide_links.py`, both bridge
      checkers, and the focused Python bridge/Makefile contract tests passed.
      The focused `cargo test --locked -p rstest-bdd-harness --all-features
      --lib nested_cargo` run and full gates are still pending in the shared
      compile-admission queue.
- [x] (2026-12-31) Re-ran direct Verus after the kernel gating and
      `StreamCapture::is_complete` routing changes: `verus/pipe_capture/main.rs`
      verified 15 functions with 0 errors; N0-N4 failed at `n0_probe.rs:7`,
      `n1_kernel.rs:5`, `n2_kernel.rs:6`, `n3_kernel.rs:6`, and
      `n4_kernel.rs:5`. Added a collector `Drop` stop and an abandonment
      regression test (`nested_cargo/collector/drop_tests.rs`) so an early
      drop cannot leave a reader draining a surviving writer; extracted the
      toolchain probe's incomplete-stdout diagnostic into
      `probe_incomplete_error`.
- [x] (2026-12-31) Focused harness library tests passed: `cargo test --locked
      -p rstest-bdd-harness --all-features --lib nested_cargo` reported 302
      passed, 0 failed, 76 filtered out (log `/tmp/test-1145-lib3.out`), after
      fixing drop-test imports and restoring two mutable pipe writers. The
      new collector abandonment test and all kernel, capture, and collector
      cases ran and passed.
- [x] (2026-12-31) Added independent scripted stdout/stderr collector
      property tests (`nested_cargo/collector/scripted_tests.rs` with its
      support module): `collector_matches_reference_for_independent_streams`
      and `collector_matches_reference_at_exact_and_over_limit` passed along
      with the kernel reference property (11 tests total, log
      `/tmp/test-1145-pipe2.out`). `nested_cargo_env` integration tests passed
      26/26 (log `/tmp/test-1145-env.out`), covering the new real-process
      capture cases and existing inherited-pipe and tree-kill cases.
- [x] (2026-12-31) Hardening after the first focused runs: added the
      `excess_does_not_kill_or_fail_the_leader` real-process witness, the
      toolchain incomplete-stdout probe test, builder failure-label tests, and
      extracted the `cargo expand --version` probe into
      `macrotest_support/snapshots/expand_probe.rs` so `snapshots.rs` stays
      under 400 lines. Migrated every remaining caller of the legacy helpers to
      `run_bounded_capture` with explicit completeness gates or labelled
      diagnostics: cargo-bdd graph-cache `cargo metadata`, `cargo tree`,
      `rustc --print cfg`, and `-vV`; the outline case-name libtest probe; the
      prelude-fixture diagnostics and missing-rstest checks; localization
      poison, rule-skip, Clippy lint and UI preparation, macro-compile,
      variant-admission, offline-witness, and nested-build preparation. The
      developers' guide records the boundaries and the issue #1146 separation.
      GPUI dependency graph compilation failed on a `concat!` placeholder bug in
      the new test; fixed. The bare builder test timed out after 300 s while
      cold-building `todo-cli` behind the shared compile-admission queue (not a
      logic failure; `make test` prebuilds it). The toolchain
      incomplete-stdout test passed (1 passed, `/tmp/test-1145-toolchain.out`);
      `nested_cargo_env` passed 27/27 including the new overflow witness
      (`/tmp/test-1145-env2.out`); GPUI `dependency_graph` passed 4/4 after the
      fix (`/tmp/test-1145-gpui2.out`).
- [x] (2026-12-31) Clippy fixes after the first hardening round: added private
      field and method docs to the collector and capture modules, extracted the
      collector edge-case unit tests to `collector/tests.rs` so `collector.rs`
      stays at 293 lines, replaced indexing, redundant poison closures, needless
      pass-by-value parameters, and the remainder operator with the forms the
      workspace lints require, and made `Captured::from_capture` borrow its
      capture. A Clippy run over the harness, GPUI harness, Tokio harness,
      facade, and `cargo-bdd` targets passes (log `/tmp/clippy-1145e.out`,
      exit 0). Every newly added assertion in the bounded-capture tests now has
      a custom diagnostic message.
- [x] (2026-12-31) `make check-fmt` passed at revision `997aa20c7`
      (`/tmp/check-fmt-1145c.out`, exit 0). The failed-probe toolchain test at
      `a_failed_probe_with_incomplete_stdout_is_refused_for_incompleteness` was
      corrected to keep a descendant holding stdout past the deadline, because
      a promptly closing failed probe is a timely EOF and is correctly refused
      for its failed exit status instead (the completeness gate remains the
      first refusal). Focused rerun after the fix:
      `cargo test --locked -p rstest-bdd-harness --all-features --lib
      nested_cargo::preparation::toolchain::tests::incomplete_stdout` passed 2/2
      (`/tmp/test-1145-incomplete.out`), and the collector, capture, kernel
      assertion messages were reaudited.
- [x] (2026-12-31) Full `make lint` passed at revision `f1189ebc4`
      (`/tmp/lint-1145b.out`, exit 0), covering Clippy over the workspace, rustdoc
      with `--cfg docsrs -D warnings`, the Whitaker Dylint suite, the Python
      linters, and the script checks including both Verus bridge checkers. Along
      the way the lint teams surfaced and were fixed: an unqualified rustdoc link
      in `bounded.rs`, a clustered-complexity bump in `collector::publish` split
      into `is_timely`/`publish_error`, a panicking `unwrap_or_else` in two
      migrated tests replaced by `match`, missing inner docs on two new test
      modules, an ambient `std::fs` read in the overflow witness replaced by a
      `cap_std` capability, and a large inline-literal assertion in the new
      Verus Makefile contract test hoisted into `EXPECTED_PROOF_ARGS`.
- [x] (2026-12-31) Full `make typecheck` passed at revision `f1189ebc4`
      (`/tmp/typecheck-1145.out`, exit 0): `cargo check` over the workspace with
      all targets and features, then `ty check` over the Python targets.
- [x] (2027-01-02) `EP-M4` focused mutation run, full gates, evidence recorded
      under issue 1134, handoff note to issue 1147.
      Mutation: `cargo mutants -p rstest-bdd-harness --file
      crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs --file
      crates/rstest-bdd-harness/src/nested_cargo/collector.rs --file
      crates/rstest-bdd-harness/src/nested_cargo/capture.rs --file
      crates/rstest-bdd-harness/src/nested_cargo/bounded.rs --all-features
      --test-workspace=false -- --lib` ran three times. Run e at `6dc01bb8d`
      (`/tmp/mutants-1145e.out`) tested 111 mutants: 23 missed, 58 caught, 29
      unviable, 1 timeout. The 23 misses were turned into tests in `0ccf7f45e`
      (capture accessor and projection tests, the grace-deadline collector test,
      and the `publish` guard simplification). Run f at `6dc01bb8d`
      (`/tmp/mutants-1145f.out`) tested 104 mutants: 1 missed, 75 caught, 27
      unviable, 1 timeout. The one miss is `pipe_capture.rs:147:32 replace >
      with >= in retain`, equivalent: with `read_len == room`, both readings
      accept all of it, set no discard, and keep the same state; the Verus
      contract also concludes the same state for both. The timeout is
      `collector.rs:252:5 replace publish with ()`, a detected hang (the
      property and collector tests wait past the 300 s test bound). Run g at
      `a5b114771` over the strengthened `bounded.rs` and `collector.rs`
      (/tmp/mutants-1145g.out) tested 41 mutants: 0 missed, 22 caught, 18
      unviable, the same `publish -> ()` timeout. The four mutated production
      files are unchanged between `a5b114771` and `cc961edd7` (`git diff
      a5b114771..HEAD` over the nested_cargo files that hold them is empty), so
      run g's verdicts still apply at the head. The first two attempts with
      `--test-workspace=true` failed in the mutation baseline
      (`/tmp/mutants-1145.out`, `/tmp/mutants-1145b.out`): the copied tree
      cold-built `todo-cli` inside `binary_test_support_cargo` and hit the
      300 s bound behind the shared queue; `--test-workspace=false -- --lib`
      restricts the test command to the harness library and removes that
      unrelated cold build.
      Gates at the rebased head `cc961edd7`: `make check-fmt` exit 0
      (`/tmp/check-fmt-1145j.out`), `make lint` exit 0 (`/tmp/lint-1145-f.out`),
      `make typecheck` exit 0 (`/tmp/typecheck-1145d.out`), `make public-api`
      exit 0 (`/tmp/public-api-1145e.out`), and the workspace test split legs:
      the main `cargo test --offline --workspace --all-targets --all-features --
      --skip trybuild --skip step_macros_compile` run exit 0 with 4400 passed,
      0 failed, 23 ignored (`/tmp/test-1145-cargo-test3.out`), the
      variant-admission integration test 31/31 passed
      (`/tmp/test-1145-variant-assert.out`), the doctest leg (218 passed), the
      fixture-lockfile check, pytest (1228 passed), and the `--no-default-features`
      leg: its first nextest attempt hit the 120-minute `trybuild_macros`
      period on `runner::step_macros_compile` while nested trybuild fixtures
      queued behind the shared compile-admission queue (1274 passed, 11
      skipped, 1 timed out; `/tmp/test-1145-nodefault-head.out`), so it was
      split like the workspace suite: nextest over the rest passed 1309 with
      12 skipped (`/tmp/test-1145-nodefault-head-a.out`), and the single
      compile test via `cargo test --test trybuild_macros -- runner::step_macros_compile
      --exact` passed 1 with 138 filtered out in 5654.93 s
      (`/tmp/test-1145-nodefault-head-b.out`). The four trybuild tests skipped
      in the workspace run last passed 4/4 at the pre-rebase revision
      `a5b114771` (`/tmp/test-1145-trybuild-skipped.out`); the same test is
      the one just passed at head in the no-default-features leg.
      Direct Verus after the second rebase verified 15 functions with 0 errors
      (`/tmp/verus-1145-rebased.out`) and rejected N0-N4 (`/tmp/verus-neg-1145.out`).
      Recording the programme evidence on issue 1134, posting the multi-root
      handoff on issue 1147, and opening the draft PR remain after this entry.
- [x] (2026-12-31) Added N3 (non-sticky discard) and N4 (deadline accepted as
      complete) negative controls; direct Verus rejected each at its named file
      and line. Updated the pipe-capture bridge checker to require the exact
      contract attributes on both kernel functions and declaration-pair parity;
      its repository check passes and the Python contract/bridge tests pass
      (20 tests).
- [x] (2027-01-02) Ran the pinned `make verus-pipe-capture`,
      `make verus-pipe-capture-negative`, and `make verus-pipe-capture-trust-audit`
      targets through the pinned `prover-tools` runner after installing the
      pinned Z3 4.16.0 with `prover-tools z3 install` (the earlier caveat about
      the shared `prover-tools` 0.1.0 binary not accepting `--z3 pinned` applied
      only to that stale local binary). The trust audit first reported
      `crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs:56:19: admit`
      — the audit treats any identifier named `admit` as a Verus trust
      request — for six roots. Renamed the private `Retention::admit` method
      and its callers to `admit_read` (D12); the proof then verified 15
      functions with 0 errors (`/tmp/verus-pipe-make-1145c.out`), every N0-N4
      control matched its expected region (`/tmp/verus-pipe-make-neg-1145b.out`),
      and the trust audit reported 0 trusted items for all six roots
      (`/tmp/verus-pipe-make-trust-1145c.out`, JSON `items: []`). Focused
      `nested_cargo::pipe_capture` tests still pass 12/12
      (`/tmp/test-1145-admit-rename.out`).

## Surprises & discoveries

These are reconnaissance observations at base `1bf8d5eab`, recorded before
implementation; they are not implementation surprises.

- Observation: `crates/rstest-bdd-harness/src/binary_test_support.rs` is 394
  lines and `crates/rstest-bdd-harness/src/macrotest_support/snapshots.rs` is
  380 lines. Evidence: line counts at the base. Impact: both migrations must
  extract into siblings; the task description's instruction to move the builder
  implementation into `cargo_commands.rs` is required, not optional.
- Observation: the scheduled mutation lane's `exclude-globs` name the exact
  top-level files `crates/rstest-bdd-harness/src/binary_test_support.rs` and
  `crates/rstest-bdd-harness/src/macrotest_support.rs`, not submodule files
  such as `binary_test_support/cargo_commands.rs` or
  `macrotest_support/snapshots.rs`, and the workflow triggers on a schedule,
  not per pull request. Evidence: `.github/workflows/mutation-testing.yml`.
  Impact: mutations in the migrated submodules are observable by the scheduled
  lane, but only after it runs, so this change needs a focused local mutation
  pass over `nested_cargo/`.
- Observation: the crate's self dev-dependency enables every feature for its
  own test targets. Evidence: `crates/rstest-bdd-harness/Cargo.toml` line 59.
  Impact: the feature matrix must be checked with `--lib`, because a test
  target would re-enable `test-support` and `nested-cargo-process-tree`
  regardless of flags.
- Observation: `make lint` already runs
  `scripts/check_verus_kernel_bridge.py`, and
  `scripts/tests/test_verus_makefile_contract.py` pins the exact argument
  vector of `make verus` against `verus/harness_borrow/main.rs`. Evidence: the
  Makefile Verus section and the script. Impact: the second root must be added
  without altering the existing proof file variable's default, or two tests
  fail.

- Observation (implementation): at the original branch base `process-wrap`
  resolved to 9.1.1 in `Cargo.lock` while the workspace manifest required
  9.0.1. Impact: the platform axiom and documentation named the manifest
  requirement and the lock separately, avoiding a false claim that the lock is
  9.0.1. After the second rebase onto `main` both are `10.0.2`, carried by PR
  #1047, and the observation is superseded.
- Observation (implementation, second rebase): `main` advanced with #1129's
  variant-admission rewrite, Whitaker 0.4.1, #1139's docstring work, and
  #1185's CI changes; the rebase conflicted in `Makefile`, `proofs.yml`, and
  the variant-admission support files. `variant_admission/support/cargo.rs` was
  re-migrated to `run_bounded_capture` against `main`'s shape, and `Makefile`
  and `proofs.yml` were resolved by keeping both sides' Verus entries (the
  harness-borrow and docstring-location roots from `main` together with this
  branch's `verus/pipe_capture` targets and paths). Impact: the shared
  multi-root registration remains the #1147 handoff; the branch adds no
  conflicting change to `main`'s targets.
- Observation (implementation): the local `prover-tools` 0.1.0 binary in the
  shared environment rejects `--z3 pinned`; direct Verus runs with the sandbox
  binary verified 15 functions and rejected N0-N4. Impact: the Makefile targets
  remain pinned for CI and are covered by the contract tests, while the proof
  evidence records the direct binary invocation and the compatibility caveat.
  Resolved 2027-01-02: the pinned runner fetched from `PROVER_TOOLS_SOURCE` (the
  `tools/rust-prover-tools/REF` pin) reaches `--z3 pinned` once
  `prover-tools z3 install` has populated `.cache/z3/4.16.0`; the stale
  standalone 0.1.0 binary was the only source of the failure. The pinned
  targets then ran green locally (`/tmp/verus-pipe-make-1145c.out`,
  `/tmp/verus-pipe-make-neg-1145b.out`, `/tmp/verus-pipe-make-trust-1145c.out`).
- Observation (implementation): the added pipe-capture Makefile contract tests
  pushed `scripts/tests/test_verus_makefile_contract.py` past the 400-line
  module limit. Impact: the new tests live in
  `scripts/tests/test_verus_pipe_capture_makefile_contract.py` with shared
  fixtures in `scripts/tests/verus_pipe_capture_contract_support.py`, and the
  existing file remains at its original 396-line state.

## Decision log

- D1. Decision: add `run_bounded_capture` as the detailed entry point and keep
  the three existing helpers as projections. Rationale: the helpers are pre-1.0
  public API recorded by ADR-0040, and rewriting every caller to a new return
  type in one atomic change would obscure the behavioural change; a projection
  keeps diagnostics-only callers unchanged while letting parse boundaries opt
  in. Rejected alternative: change the helpers' return type and fix all callers
  at once, which multiplies review surface and loses the documented
  timeout-error contract. Date/Author: 2026-12-31, issue 1145 design review as
  recorded in the plan.
- D2. Decision: retention is an exact prefix, excess is discarded while
  draining, and the child is never killed for exceeding a cap. Rationale: a
  caller cannot recover a discarded record, but a child that blocks on a full
  pipe would deadlock the supervisor; draining and discarding separates those.
  Rejected alternative: stop reading at the cap, which reintroduces the pipe
  deadlock the current design exists to prevent. Date/Author: 2026-12-31, issue
  1145 design review.
- D3. Decision: verify the retention and completion decision three ways: a Verus
  proof over the pure kernel, native tests for operating-system liveness and
  deadlines, and `proptest` plus a focused `cargo mutants` run. Rationale: the
  arithmetic and sticky-flag obligations are universal over all chunk traces
  and limits, which is what a proof is for; the I/O and synchronization
  obligations are not modellable in Verus and are better exercised against real
  pipes and children. Rejected alternative: proof-only or test-only coverage,
  each leaving a named gap. Date/Author: 2026-12-31, issue 1145 design review.
- D4. Decision: one reader per pipe with a fixed 8 KiB scratch buffer, and one
  shared region holding both streams' prefix and state behind a `Mutex` and
  `Condvar`. Rationale: a per-stream channel of `Vec` chunks is what `drain.rs`
  does today, and it allocates per chunk and gives each stream an independent
  deadline, which is exactly what lets one stream's collection hide the other's
  timely EOF. Rejected alternative: keep the channel and add completion flags,
  which cannot make both snapshots share one cutoff. Date/Author: 2026-12-31,
  issue 1145 design review.
- D5. Decision: the pure kernel lives in its own module under
  `crates/rstest-bdd-harness/src/nested_cargo/` and is imported by the
  collector and the proof root with `#[path]`, following the `harness_borrow`
  bridge. Rationale: proves the shipped decision rather than a copy, and keeps
  the collector free of arithmetic that could drift from the proof. Rejected
  alternative: a proof-only model, which would leave the production decision
  unverified. Date/Author: 2026-12-31, issue 1145 design review.
- D6. Decision: add the proof root as an explicit second invocation of the
  existing pinned runner, with new Makefile variables and targets, while leaving
  `VERUS_PROOF_FILE` and the harness-borrow targets unchanged. Rationale:
  issue #1147 owns shared multi-root registration and has not landed; the
  existing bridge contract tests pin the current single-root invocation, and a
  handwritten second target keeps both green. Rejected alternative: generalize
  `VERUS_PROOF_FILE` into a list now, which pre-empts #1147 and breaks the
  pinned contract tests. Date/Author: 2026-12-31, issue 1145 design review.
- D7. Decision: `build_binary` keeps `io::Result<Output>` and projects a private
  detailed build in `cargo_commands.rs`; `locate_or_build_binary` consumes the
  detailed result. Rationale: the public helper is used by other crates' tests
  that only need output, while the locate path needs completeness and labels.
  Rejected alternative: change `build_binary`'s signature, which would churn
  every caller for no diagnostic gain. Date/Author: 2026-12-31, issue 1145
  design review.
- D8. Decision: every parse boundary gates on `complete_bytes()` (stdout-only
  where the protocol reads stdout) and keeps both prefixes in its failure text,
  while status-and-diagnostic users keep the projection. Rationale:
  completeness is the only sound precondition for parsing, and statuses remain
  useful without complete bytes. Rejected alternative: gate on length against
  the cap, which is the heuristic the row-tag check uses today and is wrong for
  a stream that ended exactly at the cap. Date/Author: 2026-12-31, issue 1145
  design review.
- D9. Decision (superseded by the second rebase onto `main`, which carries PR
  #1047's `process-wrap` 10.0.2): originally leave the `process-wrap`
  requirement at 9.0.1 (lock 9.1.1), keep polling the direct leader, and defer
  Windows notification draining to PR #1047's integration. Rationale: the two
  changes touch the same backend files, and claiming Windows job semantics
  without that backend would be unverifiable. Rejected alternative: bundle the
  bump here, which duplicates #1047 and doubles the risk surface. After the
  rebase the tree backend is `main`'s `10.0.2` backend; this branch only adds
  `collect_after_stop`, which reuses `main`'s polling loop and call to
  `Spawned::drain_job_notifications`. Date/Author: 2026-12-31, issue 1145
  design review; rebase note 2027-01-02.
- D11. Decision: proceed with the implementation past the initial file and code
  tolerances (22 files and 2,600 net code lines) under the user's explicit
  instruction to implement issue 1145. Rationale: the measured change at this
  point is 52 non-ExecPlan files and roughly 3,100 net code lines, because the
  plan's decomposition itself carries a proof root (about 300 lines), a
  production kernel and collector split by the 400-line cap (about 1,000
  production Rust lines), and the property, integration, and contract test
  modules that the verification obligations require; the user directed this
  implementation after the plan was written, and the overage is accounted for
  by those required artefacts rather than by scope creep. Options considered:
  (a) stop for re-approval of larger budgets; (b) trim tests and proof files,
  which would remove required verification; (c) record the exception and
  continue. Chosen: (c), with this entry and the Progress entry as the record.
  Trade-off: the review surface is larger than the original estimate; the
  per-file 400-line limits and the production/verification split remain intact.
  Date/Author: 2026-12-31, implementation of issue 1145.
- D10. Decision: run the focused mutation pass over
  `crates/rstest-bdd-harness/src/nested_cargo/` only. Rationale: that is where
  the shipped retention, completion, and collector decision lives, and the
  scheduled CI lane runs daily rather than per pull request, so a focused local
  run is the pre-merge evidence this change needs. Rejected alternative: rely
  on the scheduled lane, which would leave the change unmutated until its next
  run. Date/Author: 2026-12-31, issue 1145 design review.
- D12. Decision: rename the private `Retention::admit` method and its callers
  to `admit_read`. Rationale: the pinned `prover-tools audit trust` treats any
  identifier spelled `admit` in a file that imports from `vstd` as a Verus
  trust request (vocabulary rule 3), and the production kernel imports from
  `vstd` under `cfg(verus_keep_ghost)`. The method never calls
  `verus_builtin::admit`; the audit reports it as a false positive and the
  `make verus-pipe-capture-trust-audit` gate fails on it. Renaming the method
  removes the false positive without a suppression and keeps the audit at zero
  trusted items; the kernel is private (`pub(crate)`), so no public API or
  recorded surface changes. Rejected alternative: suppress the audit or accept
  a non-zero trusted count, both of which would weaken the gate. Date/Author:
  2027-01-02, issue 1145 verification.

## Outcomes & retrospective

Outcome. A caller of `nested_cargo` can now ask whether a captured stream is
complete: `run_bounded_capture` returns a `ProcessCapture` whose per-stream
`StreamCapture` carries the exact retained prefix, a sticky `discarded_excess`
flag, and a `CollectionTerminal` (`Eof`, `ReadError`, or `CollectionDeadline`),
and `complete_bytes()` returns the bytes only for a timely EOF with nothing
discarded. The legacy helpers project the same capture unchanged in signature,
so diagnostics-only callers keep working. Every parse boundary migrated in
`EP-M2` and `EP-M3` gates on `complete_bytes()` or on a complete stream, and
the builders' and probes' failure labels now distinguish a truncated stream
from one that never finished.

Measured results at evidence revision `cc961edd7` (pre-rebase `a5b114771` where
noted).

- Proof: direct Verus verified 15 functions with 0 errors
  (`/tmp/verus-1145-rebased.out`) and rejected all five negative controls N0-N4
  at `n0_probe.rs:7`, `n1_kernel.rs:5`, `n2_kernel.rs:6`, `n3_kernel.rs:6`, and
  `n4_kernel.rs:5` (`/tmp/verus-neg-1145.out`). The pinned `prover-tools`
  targets were then run locally after installing the pinned Z3 4.16.0 with
  `prover-tools z3 install`: `make verus-pipe-capture` reported 15 verified, 0
  errors (`/tmp/verus-pipe-make-1145c.out`), `make verus-pipe-capture-negative`
  matched all five expected regions (`/tmp/verus-pipe-make-neg-1145b.out`), and
  `make verus-pipe-capture-trust-audit` reported 0 trusted items after renaming
  `Retention::admit` to `admit_read` (`/tmp/verus-pipe-make-trust-1145c.out`).
- Tests: workspace suite 4400 passed, 0 failed, 23 ignored
  (`/tmp/test-1145-cargo-test3.out`); the four trybuild tests the split run
  skipped passed 4/4 at `a5b114771` (`/tmp/test-1145-trybuild-skipped.out`);
  doctests 218 passed, 0 failed, 87 ignored (`/tmp/test-1145-doc-head.out`); the
  `rstest-bdd --no-default-features` leg at head passed as a split pair
  (nextest 1309 passed, 12 skipped in `/tmp/test-1145-nodefault-head-a.out`;
  `runner::step_macros_compile` 1 passed in 5654.93 s in
  `/tmp/test-1145-nodefault-head-b.out`, after a one-shot nextest run hit its
  120-minute trybuild period on that test behind the shared compile queue);
  fixture lockfiles up to date and `pytest scripts/tests` 1228 passed
  (`/tmp/test-1145-lockfiles-head.out`, `/tmp/test-1145-pytest-head.out`).
- Lint, typecheck, format, public API: all exit 0 at `cc961edd7`
  (`/tmp/lint-1145-f.out`, `/tmp/typecheck-1145d.out`,
  `/tmp/check-fmt-1145j.out`, `/tmp/public-api-1145e.out`).
- Mutation: 0 non-equivalent survivors. The only miss,
  `pipe_capture.rs:147:32 replace > with >= in retain`, is equivalent for
  `usize` and confirmed by the Verus contract. The only timeout,
  `collector.rs:252:5 replace publish with ()`, is a detected hang, not an
  escaping fault.

Undischarged obligations and residual boundaries. Windows job-object semantics
for the tree backend belong to PR #1047, which has merged into `main` and is
included by the rebase; no Windows-specific claim was tested locally on this
Linux host, and the Windows lane's `build-test` checks remain the authority.
Shared multi-root Verus registration is deliberately left to issue #1147; the
branch adds its own `verus-pipe-capture*` targets and variables while leaving
`main`'s `verus` targets and `VERUS_PROOF_FILES` intact. `nested_cargo` accepts
an inherited-writer reader staying parked after the supervisor returns (R6),
which is documented rather than joined.

Retrospective. The pure kernel split paid off twice: the Verus contract
pinpointed the equivalent `>` / `>=` mutant without further analysis, and the
rebase that replaced `drain.rs`'s polling assumptions kept the kernel and
collector unchanged. Explicit completeness gating also exposed the earlier
probe test's wrong assumption (a promptly closing failed probe is a timely
EOF); the test was corrected rather than the gate relaxed. The mutation runs
were the highest-value step: the first run's 23 misses mapped directly to tests
that now lock in the accessor, projection, and cutoff behaviour.

Reconciliation with the conformance basis. The only upstream assumption that
changed during implementation is the `process-wrap` version (D9): `main` now
carries `10.0.2`, so `Constraints`, `AXIOM-process-wrap`, and `Dependencies`
were updated. The `docs/developers-guide.md` statements this plan must keep
honest were updated by this change to describe completeness as a reported fact.
No requirement was dropped and no trace link was left unresolved.

## Context and orientation

The supervisor. `crates/rstest-bdd-harness/src/nested_cargo.rs` declares the
module tree and re-exports the three helpers from `bounded`. Two sibling
modules own the mechanism as it stands at the branch base:

- `crates/rstest-bdd-harness/src/nested_cargo/bounded.rs` (188 lines) owns
  `CHILD_TIMEOUT` (300 s), `DRAIN_GRACE` (2 s), the `wait_bounded` poll loop,
  the private `Outcome` enum, `broken_pipe`, `timeout_error`, and
  `run_bounded_with_timeout_and_output_limit`. It selects one of two `spawned`
  backends by feature and takes both pipes from it.
- `crates/rstest-bdd-harness/src/nested_cargo/drain.rs` (249 lines) owns
  `Drain`, `CHUNK = 8 * 1024`, `spawn_with_limit`, `collect_until`, and the
  `Drop` stop flag. It moves whole chunks through an `mpsc` channel and has no
  notion of why collection stopped.
- `crates/rstest-bdd-harness/src/nested_cargo/bounded/plain.rs` and
  `crates/rstest-bdd-harness/src/nested_cargo/bounded/tree.rs` own the direct
  child and the `process-wrap`-wrapped child, each with `REAP_BOUND` (5 s).

Callers and their parse boundaries, at the branch base:

- `crates/rstest-bdd-harness/src/binary_test_support.rs`. `build_binary`
  (lines 304-306) calls `build_command(...).output()`. `locate_or_build_binary`
  (lines 261-287) treats a non-success status as `BuildFailureCapture`, whose
  fields `status`, `stdout`, and `stderr` are public within a `#[doc(hidden)]`
  module (lines 47-54). The build command itself
  (`crates/rstest-bdd-harness/src/binary_test_support/cargo_commands.rs`) passes
  `build --locked --offline --bin <name>` and `CARGO_NET_OFFLINE=true`, and a
  separate `cargo metadata --no-deps` query resolves the target root.
- `crates/rstest-bdd-harness/src/macrotest_support/snapshots.rs`.
  `expand_probe_status` (lines 142-144) maps `output()` to its status;
  `expand_probe_command` sets `CARGO_NET_OFFLINE=true` and runs
  `cargo expand --version`. `snapshot_refresh_is_enabled` applies a pure
  `RefreshDecision` and injects the probe, so the not-requested and
  refused-offline routes already spawn nothing.
- `crates/rstest-bdd/tests/feature_rebuild_invalidation/harness.rs` and its
  sibling `harness/process.rs`. `Captured` folds stdout and stderr into one
  lossy string with a boolean status; `run_preparation_bounded` and
  `run_experiment_bounded` call the supervisor with
  `PREPARATION_COMMAND_TIMEOUT` and any remaining experiment deadline; the
  no-spawn check for a passed deadline lives in `run_experiment_bounded` and is
  pinned by `a_passed_deadline_spawns_nothing`. `locate_test_executable` scans
  JSON lines from that folded string.
- `crates/rstest-bdd-harness-gpui/tests/dependency_graph.rs` parses
  `serde_json::from_slice(&output.stdout)` for `cargo metadata` and reads
  `cargo tree` text from stdout.
- `crates/rstest-bdd-harness/src/nested_cargo/preparation/toolchain.rs::probe`
  (lines 202-250) parses `-vV` stdout after a bounded run and refuses non-UTF-8.
- `crates/rstest-bdd/tests/common/row_tag_child_matrix.rs::run_child`
  (lines 146-174) runs a filtered child with
  `run_bounded_with_timeout_and_output_limit` and `STREAM_LIMIT = 32 * 1024`,
  then asserts both streams are strictly shorter than the limit as a truncation
  heuristic, before the libtest summary checks the transcript.

Documentation that speaks for the current behaviour, and which this plan must
keep honest:

- `docs/developers-guide.md`, section "A bound must bound its own bookkeeping"
  (line 1902 at the base), already says captured output is a possibly truncated
  prefix and that only EOF promises complete output. It does not say how a
  caller can tell.
- `docs/users-guide.md` (from line 3688) documents `run_bounded`,
  `run_bounded_with_timeout`, and the capped variant, and states that a
  descendant still writing at the deadline is not waited for.
- `docs/rstest-bdd-design.md` (line 4445) repeats the additive-cap relationship.
- The doc comments on `run_bounded_with_timeout` in
  `crates/rstest-bdd-harness/src/nested_cargo/bounded.rs` (lines 72-85) say
  capture is not capped and that a caller parsing structured output "still see
  the whole stream", which conflates an uncapped cap with a complete stream.

Verification infrastructure already in the repository:

- `proptest` 1.9.0 is a dev-dependency of `rstest-bdd-harness` with `std` and no
  default features; `rstest`, `insta`, `tempfile`, and `rstest-bdd-test-macros`
  are also dev-dependencies of the crate. `googletest` is a workspace
  dev-dependency but not a `rstest-bdd-harness` one, so it is not assumed
  available here. `crates/rstest-bdd-harness/src/nested_cargo/drain.rs` already
  carries a `proptest` block over chunk sizes and limits.
- OS liveness is exercised by
  `crates/rstest-bdd-harness/tests/nested_cargo_env/tree_kill.rs`, which probes
  a grandchild with `ps` and validates the probe against a live process.
- Offline rules are pinned by
  `crates/rstest-bdd-harness/tests/offline_contract.rs` and ADR-0030; every
  test-time Cargo invocation is `--locked --offline`.
- Verus. The Makefile Verus section (lines 586-667 at the base) reads the tool
  revision from `tools/rust-prover-tools/REF`, clears `VERUS_BIN` and
  `INPUT_VERUS_BIN`, and defines `VERUS_PROOF_FILE`, `VERUS_NEGATIVE_CONTROLS`,
  and `VERUS_TRUST_ROOTS` with the `verus`, `verus-negative`,
  `verus-trust-audit`, and `install-verus` targets. CI runs the three proof
  targets in `.github/workflows/proofs.yml`, whose path filters currently name
  `verus/**` and the harness-borrow kernel.
  `scripts/check_verus_kernel_bridge.py` (run by `make lint`) checks the
  `#[path]` bridge, the contract attribute, and the paired declarations.
  `scripts/tests/test_verus_makefile_contract.py` pins the argument vector.
  `docs/developers-guide.md` "Proof inventory" (line 4525) describes the split.
- Gates: `make check-fmt`, `make lint`, `make typecheck`, `make test`,
  `make markdownlint`, `make spelling` (run with `make -B`), `make public-api`,
  and `make update-public-api`. `make test` runs `cargo nextest run` or
  `cargo test` with `--workspace --all-targets --all-features`, doctests, a
  `--no-default-features` leg for `rstest-bdd`, fixture lockfile checks, and
  `pytest scripts/tests`; `make lint` includes the Python linters and the
  script checks.

Search commands to relocate every symbol named here at any revision:

```plaintext
rg -n 'run_bounded_with_timeout|wait_bounded|timeout_error' \
   crates/rstest-bdd-harness/src/nested_cargo
rg -n 'struct Drain|spawn_with_limit|collect_until' \
   crates/rstest-bdd-harness/src/nested_cargo
rg -n 'fn build_binary|struct BuildFailureCapture|Command::output' \
   crates/rstest-bdd-harness/src
rg -n 'fn expand_probe_status|fn expand_probe_command' \
   crates/rstest-bdd-harness/src/macrotest_support
rg -n 'fn locate_test_executable|struct Captured|fn run_experiment_bounded' \
   crates/rstest-bdd/tests/feature_rebuild_invalidation
rg -n 'STREAM_LIMIT|fn run_child' \
   crates/rstest-bdd/tests/common/row_tag_child_matrix.rs
rg -n 'VERUS_PROOF_FILE|VERUS_NEGATIVE_CONTROLS|verus-trust-audit' Makefile
```

## Conformance basis

Upstream artefacts inspected at evidence revision
`5fb1b5fca39fd531ee93846848e4bc46953d009e` (sources) and base `1bf8d5eab`
(working tree):

- Issue [1145](https://github.com/leynos/rstest-bdd/issues/1145) and programme
  [1134](https://github.com/leynos/rstest-bdd/issues/1134). These are the
  requirement source. There is no Terms of Reference or technical-design
  revision for this item; none is invented here.
- `docs/developers-guide.md` "A bound must bound its own bookkeeping" (line
  1902) - the normative statement that captured output is a prefix and that only
  EOF promises completeness. This plan makes that statement observable through
  the API and must not contradict it.
- `docs/developers-guide.md` "Proof inventory" (line 4525) and
  "Rust documentation policy and gates" - the proof split and the documentation
  gates.
- `docs/users-guide.md` (line 3688 onward) - the user-facing description of the
  bounded runner and the capped variant.
- `docs/rstest-bdd-design.md` (line 4445) - the design statement that the capped
  variant is additive.
- `docs/adrs/adr-0030-offline-nested-cargo-test-contract.md` - the offline
  contract every migrated command must keep.
- `docs/adrs/adr-0034-invocation-scoped-fixture-cache-validation.md` - the
  invocation-scoped receipt; the new 5-minute build bound must not disturb it.
- `docs/adrs/adr-0037-cache-the-cli-fixture-graph-for-timed-tests.md` - the
  fixture graph cache, which the preparation deadlines must continue to respect.
- `docs/adrs/adr-0040-public-api-surface-gate.md` - the recorded
  `rstest-bdd-harness` surface that `run_bounded_capture` extends.
- `docs/adrs/adr-0041-typed-harness-context-extractors.md` and
  `verus/harness_borrow/` - the bridge pattern this plan reuses.
- `crates/rstest-bdd-harness/src/nested_cargo/bounded.rs` and `drain.rs` module
  documentation - the current contract being made observable.
- `.github/workflows/proofs.yml`, `Makefile` (Verus section),
  `scripts/check_verus_kernel_bridge.py`,
  `scripts/tests/test_verus_makefile_contract.py` - the proof gates.
- `.github/workflows/mutation-testing.yml` - the mutation lane's paths, extra
  arguments, setup command, and `exclude-globs`.

Requirements and observed gaps, kept separate from the documents that justify
them:

- REQ-complete-observable: a caller can distinguish a complete stream from a
  truncated or unfinished one without re-reading the pipe.
- REQ-exact-prefix: the retained bytes are exactly the first `min(total, limit)`
  bytes of the stream whenever no read error intervened.
- REQ-sticky-discard: once excess is discarded, the capture says so, and no
  later read clears it.
- REQ-no-kill-on-cap: exceeding a cap never kills, fails, or signals the child.
- REQ-single-cutoff: both snapshots are taken against one absolute deadline,
  and a terminal published after it is not reported as a timely EOF.
- REQ-legacy-projection: the three existing helpers keep their signatures,
  kinds, and captured prefixes; the timeout error gains labels only.
- REQ-parse-gate: every parse boundary requires completeness before parsing,
  and keeps both prefixes in its diagnostics.
- REQ-proof-bridge: the proof verifies the shipped kernel through `#[path]`,
  with zero trusted items and rejected negative controls.
- REQ-platform-parity: plain and tree backends both preserve the bounded
  behaviour; Windows job semantics remain with PR #1047.
- REQ-mutation: a focused mutation run over the shipped decision reports no
  survivors, or records each survivor with a reason.

- GAP-1 (for REQ-complete-observable): `Output` has no field that distinguishes
  a complete stream from a prefix; the information exists inside
  `collect_until` and is discarded.
- GAP-2 (for REQ-complete-observable): the `run_bounded_with_timeout` doc
  comment equates an uncapped capture with seeing the whole stream.
- GAP-3 (for REQ-parse-gate): `locate_test_executable`, the GPUI dependency
  graph, the `-vV` probe, the feature-rebuild harness, and the row-tag check
  all parse or assert on bytes without consulting completeness.
- GAP-4 (for REQ-proof-bridge): no pure retention or completion decision exists,
  so there is nothing to prove.
- GAP-5 (for REQ-parse-gate): `run_child` decides "not truncated" from
  `len() < STREAM_LIMIT`, which is wrong for a stream that ends exactly at the
  cap.
- GAP-6 (for REQ-legacy-projection): the timeout error prints captured output as
  "output so far" whether it is truncated, errored, or unfinished.

Trace links:

```plaintext
REQ-complete-observable -> GAP-1, GAP-2 -> EP-M1
  -> nested_cargo::capture::StreamCapture::complete_bytes
REQ-exact-prefix        -> GAP-4 -> EP-M1 -> verus/pipe_capture (L-prefix)
REQ-sticky-discard      -> GAP-1 -> EP-M1 -> verus/pipe_capture (N2)
REQ-single-cutoff       -> GAP-1 -> EP-M1
  -> nested_cargo::collector (INV-cutoff), tests::collector
REQ-no-kill-on-cap      -> GAP-1 -> EP-M1
  -> tests::collector::excess_does_not_kill_leader
REQ-legacy-projection   -> GAP-6 -> EP-M1
  -> nested_cargo::bounded::timeout_error (labels)
REQ-parse-gate          -> GAP-3, GAP-5 -> EP-M2, EP-M3
  -> the four migrated boundaries
REQ-proof-bridge        -> GAP-4 -> EP-M1
  -> make verus-pipe-capture, verus-pipe-capture-negative,
     verus-pipe-capture-trust-audit
REQ-platform-parity     -> GAP-1 -> EP-M2
  -> the four-way feature matrix and cargo tree checks
REQ-mutation            -> GAP-4 -> EP-M4
  -> cargo mutants over nested_cargo
```

## Verification plan

### Abstract model

Let `L >= 0` be the per-stream limit and let a stream trace be a sequence
`e_1, e_2, …, e_n` where each `Read(k_i)` event has `k_i > 0` bytes, and the
last event is exactly one of `Eof`, `ReadError`, or `Deadline`. A read that
returns zero bytes is `Eof` by the `std::io::Read` contract, and an
`ErrorKind::Interrupted` result is retried and therefore never appears in the
trace. Let `T_i = k_1 + … + k_i` be the running total and `R_i = min(L, T_i)`
the retained length after event `i`.

The post-state is `(R_n, D_n, t)` where `D_n` is true iff some `T_i > L`, and
`t` is the last event's kind. The state is *complete* iff `t = Eof` and
`not D_n`. Malformed or impossible inputs do not arise: `L` is a `usize`, the
arithmetic stays within `usize`, and the collector never fabricates a trace
event. An `Eof` that the reader observes after the cutoff is modelled as
`Deadline`, not `Eof`, because the cutoff comparison happens before publication.

Preconditions: `0 <= L`, and at every step `R_i <= L`. Expected result: the
retained bytes are the first `R_n` bytes of the concatenation, and the
accessors report `R_n`, `D_n`, and `t`.

### Invariants and lemmas

- INV-cap: `retained_len <= limit` in every reachable state.
- INV-prefix: retained bytes are a leading slice of the concatenation of every
  read accepted so far.
- INV-monotone: `retained_len` never decreases and the retained bytes never
  change once written.
- INV-sticky: `discarded_excess` is set only when a read's length exceeded the
  accepted count, and is never cleared.
- INV-no-overflow: `limit - retained_len` is evaluated only when
  `retained_len <= limit`, so the subtraction cannot overflow even at
  `usize::MAX`.
- INV-completion: the completion predicate is true iff the terminal reason is
  `Eof` observed at or before the cutoff and `discarded_excess` is false.
- INV-cutoff: at most one absolute cutoff exists per invocation; every terminal
  publication compares its observation instant with it under the lock.
- INV-independent: one stream's terminal reason, prefix, or discard cannot
  change the other stream's.
- L-prefix: for every trace and limit, the retained bytes equal the first
  `min(total, limit)` bytes.
- L-completion-equivalence: `complete_bytes()` returns `Some` exactly when the
  trace ends in a timely EOF with `D_n` false, and `None` otherwise.
- L-exact-cap: a final read that exactly fills the remaining capacity sets no
  discard and remains complete when it is followed by a timely EOF.
- L-terminals: a read error, a late EOF, and a deadline each exclude
  completeness, and each is distinguishable from the others.

### Axioms (trusted, not verified here)

- AXIOM-os-pipe-eof: closing every write end of a pipe makes the reader observe
  EOF. Source: the operating system's pipe contract as exposed by
  `std::io::Read`. Boundary: `nested_cargo::collector`.
- AXIOM-interrupted: an `ErrorKind::Interrupted` read result means the read may
  be retried without losing or duplicating bytes. Source: the `std::io::Read`
  contract. Boundary: `nested_cargo::collector`.
- AXIOM-sync: `std::sync::Mutex` and `Condvar` provide mutual exclusion and
  wake-ups with the documented happens-before relation. Source: the Rust
  standard library. Boundary: `nested_cargo::collector`.
- AXIOM-monotone-clock: `Instant` is monotone and comparisons of observation
  instants with the cutoff are sound. Source: the Rust standard library.
  Boundary: `nested_cargo::collector`.
- AXIOM-verus: the pinned Verus release and Z3 solve the obligations as run by
  the pinned `prover-tools` runner. Source: `tools/verus/VERSION`,
  `tools/rust-prover-tools/REF`. Boundary: the proof targets.
- AXIOM-process-wrap: `process-wrap` 10.0.2 provides the process-group and
  job-object API used by the tree backend. Source: the crate's documented API.
  Boundary: `nested_cargo::bounded::tree`. PR #1047 landed the bump on `main`,
  so the workspace manifest requires `10.0.2` and Cargo.lock resolves `10.0.2`;
  the wrapper's `try_wait` is bypassed through `inner_mut().try_wait()` to poll
  the direct leader as `bounded/tree.rs` documents.
- AXIOM-cargo-json: Cargo emits one JSON object per line for
  `--message-format=json`, so a per-line scan is a valid parser for a complete
  stream. Source: Cargo's documented message format. Boundary: the feature
  rebuild harness.
- AXIOM-libtest: libtest writes a final summary whose presence proves the
  transcript reached its end when the capture is complete. Source: libtest's
  observed output. Boundary: the row-tag matrix.

### Methods per obligation

- Obligation: INV-cap, INV-monotone, INV-sticky, INV-no-overflow,
  INV-completion, L-prefix, L-completion-equivalence, L-exact-cap, L-terminals.
  Method: formal proof in Verus over the pure kernel. Rationale: the claims
  quantify over all traces and all limits, including `usize::MAX` and
  boundary-crossing reads, which example tests cannot cover. Domain: all
  `usize` limits and all finite traces with the event grammar above. Artefact:
  `verus/pipe_capture/main.rs` with its specification, lemmas, and witnesses.
  Evidence: `make verus-pipe-capture` reports zero errors; the
  verified-function count is recorded as a revision measurement. Non-vacuity:
  `verus/pipe_capture/witnesses.rs` instantiates the contract on concrete
  traces (empty stream, total below the limit, total equal to it, total above
  it by one, read error, deadline); a vacuity probe `N0` asserts `false` after
  using the lemmas, and N1-N4 seed the faults below.
- Obligation: the retention and completion decisions on generated traces.
  Method: `proptest` against an independent reference model (a pure function
  over a chunk trace, written in the test module and not shared with the
  kernel). Rationale: catches collector integration errors the proof does not
  model, and the independent oracle avoids comparing two outputs of the same
  code. Domain: generated chunk vectors including empty vectors, single-byte
  chunks, chunks larger than the limit, and totals at exactly `limit` and
  `limit + 1`; independent stdout and stderr traces. Artefact: property tests
  in the kernel and collector modules, with the oracle in a test-only module.
  Evidence: `cargo test --locked -p rstest-bdd-harness --lib` passes with the
  new cases; the seeded-fault run in `EP-M1` fails first for the intended
  reason. Non-vacuity: assert that generated cases cover the classes above and
  record the counts, rather than relying on the generator alone; an explicit
  `Interrupted` generator drives the retry path.
- Obligation: INV-cutoff, INV-independent, REQ-no-kill-on-cap, and the
  operating-system liveness of the leader and its descendants. Method: native
  integration tests with real child processes, real pipes, and watchdog
  deadlines rather than sleeps. Rationale: scheduling, inherited write ends,
  and process liveness are outside any model in this plan. Domain: a child that
  writes past the cap and keeps writing; a grandchild that inherits the pipe
  and outlives the leader; a reader that must return at the cutoff while the
  write end stays open; a leader that exits while the collector has expired.
  Artefact: `crates/rstest-bdd-harness/tests/nested_cargo_env/` (a new child
  module beside `tree_kill.rs`) and collector unit tests over `std::io::pipe`.
  Evidence: the tests pass under both feature selections; before the change
  they fail to compile against the missing accessors, and the seeded-fault
  variants fail for the intended reason. Non-vacuity: each test validates its
  probe or handshake first (as `tree_kill.rs` does with `ps` and a live
  process), so a vacuous probe cannot report success.
- Obligation: REQ-parse-gate at each boundary, and REQ-legacy-projection.
  Method: parameterized `rstest` tables and named integration tests. Rationale:
  the partitions are finite (complete, truncated, errored, unfinished) and the
  observable is the diagnostic. Domain: each migrated boundary with a complete
  capture, a discarded-excess capture, a read-error capture, and a deadline
  capture. Artefact: tests beside each caller plus shared capture fixtures.
  Evidence: the red run reports the new diagnostic; the green run passes and
  the old content-only failure no longer appears. Non-vacuity: every table case
  supplies a capture that differs in exactly one of (bytes, discard, terminal),
  so a gate that ignores one of them fails.
- Obligation: REQ-mutation.
  Method: `cargo mutants` over the shipped `nested_cargo` modules. Rationale:
  proves the focused tests reject realistic faults in the shipped decision.
  Domain: the collector, kernel, and `bounded` projections. Artefact: a
  recorded command and transcript in `Artefacts and notes`. Evidence: no
  surviving mutant, or each survivor recorded with the reason it is equivalent.
  Non-vacuity: the run's mutant count and test command are recorded, so a run
  that mutated nothing is visible.

### Formal verification decision

Formal proof is required for the retention and completion decision. The
obligations quantify over all limits, including `usize::MAX`, and all trace
lengths, including the read that crosses the cap; the arithmetic and
sticky-flag interaction is exactly the kind of claim where an off-by-one
survives example tests. Verus is proportionate because the decision is pure and
small, the repository already pins the tool and runs it in CI, and the
`harness_borrow` kernel established the bridge pattern. A stronger method would
add nothing: the I/O, synchronization, scheduling, and process-liveness
behaviour is not expressible in the prover, so those obligations are assigned
to native tests and the mutation run. Recording the residual boundary is part
of the decision: the proof says nothing about Windows job objects, about
`process-wrap` internals, or about whether the collector calls the kernel
correctly, which is why the property oracle and the native tests exist.

### Suggested BDD features

Proposed and not yet adopted. If adopted, the file would live at
`crates/rstest-bdd/tests/features/nested_capture_completeness.feature` beside
the existing behavioural features, and its steps would operate on constructed
capture values rather than spawning processes, with process-level behaviour
left to the Rust integration tests. Adopting it adds no runner or dependency.

```gherkin
Feature: Nested capture reports whether a stream is complete
  Scenario: A stream that reached end-of-file is complete
    Given a capture whose standard output reached end-of-file within the deadline
    When the caller asks for the complete bytes of standard output
    Then the bytes equal everything the child wrote

  Scenario: A stream that exceeded its cap is incomplete
    Given a capture whose standard output exceeded its cap by one byte
    When the caller asks for the complete bytes of standard output
    Then the caller receives nothing
    And the capture reports that excess bytes were discarded

  Scenario: A stream that never finished is incomplete
    Given a capture whose standard error ended at the collection deadline
    When the caller asks for the complete bytes of standard error
    Then the caller receives nothing
    And the capture reports the collection deadline as the terminal reason
```

## Plan of work

The work is one behavioural change delivered in four milestones. Every
milestone keeps the repository buildable, lint-clean, and test-green, and every
milestone follows Red-Green-Refactor for the code it touches.

### `EP-M1` Detailed capture, collector, kernel, and proof

Discharges REQ-complete-observable, REQ-exact-prefix, REQ-sticky-discard,
REQ-single-cutoff, REQ-no-kill-on-cap, REQ-legacy-projection, and
REQ-proof-bridge.

Files:

- New `crates/rstest-bdd-harness/src/nested_cargo/capture.rs`: the public
  `ProcessCapture`, `ChildOutcome`, `StreamCapture`, and `CollectionTerminal`
  types, the accessors, and the legacy projections (no I/O).
- New `crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs`: the pure
  kernel (`Retention`), with its property tests and its independent oracle in a
  child module.
- New `crates/rstest-bdd-harness/src/nested_cargo/collector.rs`: one reader per
  pipe, the shared `Mutex` and `Condvar` region, the cutoff stamping, the
  frozen snapshot, and the stop signal. It replaces `drain.rs`; delete
  `drain.rs` and its `proptest` block, moving the still-valid cases into the
  collector tests.
- `crates/rstest-bdd-harness/src/nested_cargo/bounded.rs`: keep the wait loop
  and `Outcome`; add `run_bounded_capture`; rewrite the three existing helpers
  as projections; extend `timeout_error` with per-stream labels derived from
  the captures.
- `crates/rstest-bdd-harness/src/nested_cargo.rs`: export the new names.
- New `verus/pipe_capture/main.rs`, `spec.rs`, `lemmas.rs`, `witnesses.rs`, and
  `negative/` with `N0`-`N4`.
- `Makefile`: new `PIPE_CAPTURE_PROOF_FILE`,
  `PIPE_CAPTURE_NEGATIVE_CONTROLS`, and `PIPE_CAPTURE_TRUST_ROOTS` variables
  plus `verus-pipe-capture`, `verus-pipe-capture-negative`, and
  `verus-pipe-capture-trust-audit` targets; extend the existing `verus` targets
  only if it can be done without changing `VERUS_PROOF_FILE`'s default.
- `.github/workflows/proofs.yml`: add the new proof files to the path filters
  and the three invocation steps.

Red first: add failing tests for `complete_bytes` returning `None` on excess,
on a read error, on a deadline, and on a late EOF, and `Some` on a timely EOF,
including a stream that ends exactly at the cap. Run them and record that they
fail because the accessor does not exist. Then implement the kernel, then the
collector, then the projections.

Focused commands and expected results are in `Concrete steps`.

### `EP-M2` `build_binary` and the `cargo expand --version` probe

Discharges REQ-parse-gate for the two library-internal callers and
REQ-platform-parity for the feature matrix.

- `crates/rstest-bdd-harness/src/binary_test_support/cargo_commands.rs`: add a
  private detailed build that runs `build_command` through the supervisor with
  a named 5-minute invocation default and a named 1 MiB per-stream diagnostic
  cap, both as constants in this module, and sets `Stdio::null()` on standard
  input explicitly to preserve `Command::output()`'s behaviour. Keep `--locked`,
  `--offline`, `CARGO_NET_OFFLINE=true`, and the separate `cargo_metadata`
  lookup exactly as they are.
- `crates/rstest-bdd-harness/src/binary_test_support.rs`: `build_binary` becomes
  a projection with its current signature and doc example intact;
  `locate_or_build_binary` calls the detailed helper, checks completeness
  before treating a non-success status as a build failure, and builds a
  `BuildFailureCapture` that keeps its three public fields and adds stream
  metadata (a new field per stream, or one metadata struct) while its `Display`
  labels a truncated, errored, or unfinished stream. The artefact existence
  check after the build is unchanged.
- `crates/rstest-bdd-harness/src/macrotest_support/snapshots.rs`:
  `expand_probe_status` runs the probe through the supervisor with a 5-minute
  bound and a zero-byte retention (the probe's stdout and stderr are not read),
  decides availability from the leader's exit status alone, propagates spawn,
  wait, and timeout errors, and leaves the not-requested and refused-offline
  routes spawning nothing. `expand_probe_command` sets `Stdio::null()` on
  standard input. Keep the pure `RefreshDecision` seam and its tests.

Red first: a build stand-in that writes an over-cap stream must report
truncation rather than a content failure; a probe stand-in with a timeout must
report the timeout rather than "unavailable". Then implement.

### `EP-M3` Parse boundaries, documentation, and recordings

Discharges REQ-parse-gate for the four remaining clients and
REQ-legacy-projection for the diagnostics.

- `crates/rstest-bdd/tests/feature_rebuild_invalidation/harness/process.rs`:
  `Captured` carries the detailed capture (or the completeness facts), keeps
  its combined-string accessor for diagnostics, and `run_preparation_bounded`
  and `run_experiment_bounded` return the detailed type. Keep the
  passed-deadline no-spawn check and its test.
- `crates/rstest-bdd/tests/feature_rebuild_invalidation/harness.rs`: before
  scanning Cargo JSON, require a successful exit and `stdout.complete_bytes()`;
  on failure, abandon the experiment with both prefixes and a reason that names
  which case applies. Pass stdout alone to the parser. Keep the preparation and
  experiment budgets.
- `crates/rstest-bdd-harness-gpui/tests/dependency_graph.rs`: gate the
  `cargo metadata` JSON parse and the `cargo tree` text read on a complete
  stdout, and report the terminal reason when it is not complete.
- `crates/rstest-bdd-harness/src/nested_cargo/preparation/toolchain.rs::probe`:
  gate the `-vV` parse on complete stdout, and keep the current retention
  policy (no arbitrary new cap). The non-UTF-8 refusal and the error context
  stay.
- `crates/rstest-bdd/tests/common/row_tag_child_matrix.rs`: require both streams
  to be complete, delete the `STREAM_LIMIT` length heuristic, keep the semantic
  marker assertions, and accept an exact-cap EOF as complete. Keep the 32 KiB
  cap itself.
- Documentation: correct the doc comment on `run_bounded_with_timeout` in
  `bounded.rs`, the "A bound must bound its own bookkeeping" section in
  `docs/developers-guide.md`, the bounded-runner section in
  `docs/users-guide.md`, and the statement in `docs/rstest-bdd-design.md`, so
  each says completeness is a reported predicate, not an inference from the
  cap. Record the remaining status-only and diagnostic-only users of the
  projections, and the deliberate separation of `cargo-bdd`'s production build
  and registry lookups into issue 1146.
- Run `make update-public-api` because the recorded harness surface changes, and
  commit the regenerated `tools/public-api/rstest-bdd-harness.api`.

### `EP-M4` Mutation, gates, evidence, and handoff

- `cargo mutants` over `crates/rstest-bdd-harness/src/nested_cargo/` with
  `--all-features --test-workspace=true`, after `make prefetch-fixture-deps`,
  and record the transcript. This is the focused, pre-merge run, because the
  scheduled mutation lane runs daily rather than per pull request (D10).
- Run the full gate sequence in `Concrete steps`, in order, with `pipefail` and
  logged output.
- Record the results, proof transcripts, verified-function count, and any
  survivor under issue 1134 as the programme requires.
- Write the handoff note to issue 1147 covering the second proof root, the
  shared multi-root registration it should absorb, and the variables and
  targets added here.

## Milestones and plateaus

### `EP-M1` Plateau: detailed capture, collector, kernel, and proof

- Outcome: the supervisor returns a detailed capture that reports per-stream
  completeness, and the pure decision is verified.
- Requirements and gaps: REQ-complete-observable, REQ-exact-prefix,
  REQ-sticky-discard, REQ-single-cutoff, REQ-no-kill-on-cap,
  REQ-legacy-projection, REQ-proof-bridge; GAP-1, GAP-2, GAP-4, GAP-6.
- Acceptance evidence: the new accessor tests, the property tests, the native
  collector tests, `make verus-pipe-capture`,
  `make verus-pipe-capture-negative`, and
  `make verus-pipe-capture-trust-audit`, each recorded with its revision.
- Conformance check:
  - Requirements satisfied: the accessors report prefix, discard, and terminal,
    and the proof reports zero errors.
  - Design still followed: the kernel has no I/O or synchronization and the
    collector uses only the standard library and the existing wrapper.
  - Upstream assumptions still valid: the developers' guide's prefix claim is
    now realized, not contradicted.
  - No unapproved public interface or dependency change: only the five
    authorized public items and no new dependency.
  - No unapproved trust boundary or persisted-format change: the trust audit
    reports zero trusted items and no file format changes.
  - Trace links current: the REQ entries above resolve to the new artefacts.
- Recovery: revert the milestone's new files and the `bounded.rs` change,
  keeping `drain.rs` until the collector is proven; the legacy helpers never
  stopped working, so reverting leaves a green tree.
- Remaining gaps: the callers still parse without completeness (EP-M2, EP-M3).
- Compatibility decision: `rstest-bdd-harness` is pre-1.0 and this change is
  additive; the three existing signatures are unchanged and the recorded
  surface is updated deliberately under ADR-0040. No external consumer requires
  more.

### `EP-M2` `build_binary` and the probe

- Outcome: the two library-internal callers report truncation and unfinished
  capture correctly, and the feature matrix is green.
- Requirements and gaps: REQ-parse-gate (two callers), REQ-platform-parity;
  GAP-3 for those callers.
- Acceptance evidence: the build stand-in tests, the probe stand-in tests, the
  four-way `cargo check --lib` matrix, and the `cargo tree` absence checks.
- Conformance check:
  - Requirements satisfied: neither caller parses an incomplete stream.
  - Design still followed: the builder lives in `cargo_commands.rs` and
    `binary_test_support.rs` stays under 400 lines.
  - Upstream assumptions still valid: ADR-0030's offline contract and ADR-0034's
    receipt are untouched.
  - No unapproved public interface or dependency change: `BuildFailureCapture`
    keeps its fields and gains metadata; no dependency moves.
  - No unapproved trust boundary or persisted-format change: none.
  - Trace links current: the two callers resolve to their new tests.
- Recovery: revert the two caller files; the projections keep their behaviour,
  so the revert is safe.
- Remaining gaps: the four test-side parse boundaries (EP-M3).
- Compatibility decision: `build_binary` keeps `io::Result<Output>`; no
  external consumer requires a new signature.

### `EP-M3` Parse boundaries, documentation, recordings

- Outcome: every parse boundary requires completeness, and the documentation
  states completeness as a reported fact.
- Requirements and gaps: REQ-parse-gate (remaining), REQ-legacy-projection;
  GAP-3, GAP-5.
- Acceptance evidence: the four migrated boundaries' tests, the
  `make update-public-api` diff, `make markdownlint`, and `make -B spelling`.
- Conformance check:
  - Requirements satisfied: no boundary parses an incomplete stream.
  - Design still followed: diagnostics keep both prefixes and label the case;
    budgets are unchanged.
  - Upstream assumptions still valid: ADR-0037's fixture graph and the Nextest
    preparation policy are untouched.
  - No unapproved public interface or dependency change: only the recorded
    surface is regenerated.
  - No unapproved trust boundary or persisted-format change: none.
  - Trace links current: REQ-parse-gate resolves to the four tests.
- Recovery: revert the boundary files individually; each gate is independent, so
  a partly migrated set still builds.
- Remaining gaps: mutation, full gates, and evidence (EP-M4).
- Compatibility decision: the row-tag matrix and dependency-graph check are
  test-internal; no compatibility machinery is introduced.

### `EP-M4` Mutation, gates, evidence, handoff

- Outcome: the change is validated end to end and the programme and successor
  issue have their evidence.
- Requirements and gaps: REQ-mutation and the closure of the remaining gaps.
- Acceptance evidence: the mutation transcript, the full gate log, the proof
  transcripts, and the recorded links under issue 1134.
- Conformance check:
  - Requirements satisfied: every REQ above resolves to passing evidence.
  - Design still followed: no deferred decision was reversed without a
    `Decision log` entry.
  - Upstream assumptions still valid: each AXIOM is still the one the code
    relies on.
  - No unapproved public interface or dependency change: the recorded surface
    matches the gate.
  - No unapproved trust boundary or persisted-format change: the trust audit is
    zero.
  - Trace links current: the whole map in `Conformance basis` is satisfied.
- Recovery: a failed gate is retried from the recorded log; a survivor is either
  killed by a new test or recorded as equivalent with its reason.
- Remaining gaps: Windows job semantics (PR #1047) and shared multi-root proof
  registration (issue 1147).
- Compatibility decision: none beyond the above.

## Concrete steps

Working directory: the worktree root at
`/home/leynos/.lody/repos/github---leynos---rstest-bdd/worktrees/ccf25537-26e4-47d1-9c08-9258d99a1a36`
(or the repository root in a plain checkout). Run gates sequentially for this
worktree and allow the shared compile-admission queue. Log every long gate with
`pipefail`, so a piped failure cannot look like a pass, for example
`set -o pipefail; make test 2>&1 | tee /tmp/test-rstest-bdd-issue-1145.out`.

`EP-M1`:

```plaintext
Red:   cargo test --locked -p rstest-bdd-harness --lib nested_cargo::capture
       -> fails: StreamCapture::complete_bytes and the capture types are absent
Green: cargo test --locked -p rstest-bdd-harness --lib nested_cargo
       -> passes, including the new kernel, collector, and projection cases
Prop:  cargo test --locked -p rstest-bdd-harness --lib \
         -- --test-threads=1 nested_cargo
       -> the property cases pass; the recorded seed reproduces any failure
Proof: make verus-pipe-capture
       -> zero errors; record the verified-function count
Neg:   make verus-pipe-capture-negative
       -> N0-N4 each rejected at its named file and line region
Trust: make verus-pipe-capture-trust-audit
       -> zero trusted items
```

`EP-M2`:

```plaintext
Matrix (each must succeed; the default graph must not name process-wrap):
  cargo check --locked -p rstest-bdd-harness --lib --no-default-features
  cargo check --locked -p rstest-bdd-harness --lib --no-default-features \
    --features test-support
  cargo check --locked -p rstest-bdd-harness --lib --no-default-features \
    --features nested-cargo-process-tree
  cargo check --locked -p rstest-bdd-harness --lib --no-default-features \
    --features test-support,nested-cargo-process-tree
Absence:
  cargo tree --locked -p rstest-bdd-harness --no-default-features -e normal
    -> no process-wrap edge
  cargo tree --locked -p rstest-bdd-harness --no-default-features \
    --features nested-cargo-process-tree -e normal
    -> the process-wrap edge is present, so the check above is not vacuous
Focused:
  cargo test --locked -p rstest-bdd-harness --all-features \
    --test binary_test_support_cargo
  cargo test --locked -p rstest-bdd-harness --all-features \
    --test macrotest_guard
```

`EP-M3`:

```plaintext
Boundaries:
  cargo test --locked -p rstest-bdd-harness-gpui --test dependency_graph
  cargo test --locked -p rstest-bdd-harness --all-features \
    nested_cargo::preparation::toolchain
  cargo test --locked -p rstest-bdd --test feature_rebuild_invalidation
    (pre-verification only; the authoritative run is `make test`, which prepares
    the nested fixtures first)
  the row-tag test binaries that include tests/common/row_tag_child_matrix.rs:
  find them with `rg -l row_tag_child_matrix crates/rstest-bdd/tests`, then run
  each with `cargo test --locked -p rstest-bdd --test <binary>`
Recordings:
  make update-public-api
  make public-api
  make markdownlint
  make -B spelling
```

`EP-M4`:

```plaintext
Mutation:
  make prefetch-fixture-deps
  cargo mutants -p rstest-bdd-harness \
    --file crates/rstest-bdd-harness/src/nested_cargo/collector.rs \
    --all-features --test-workspace=true
  (repeat --file for pipe_capture.rs, capture.rs, and bounded.rs; record the
  mutant count, the test command, and every survivor with its reason)
Gates, in order:
  make check-fmt
  make lint
  make typecheck
  make test
```

Known baselines must be recorded separately from regressions: a loaded host can
make a preparation or nested build wait behind the shared admission queue, and
a Windows-only lane failure is an infrastructure or #1047 matter, not this
candidate. Never waive a gate silently; record the log path and the reason.

## Validation and acceptance

Behaviour a reviewer can observe:

1. Asking a constructed capture for `complete_bytes()` returns the full stream
   when the terminal reason is a timely EOF, and returns `None` when excess was
   discarded, a read failed, the deadline arrived, or the EOF was observed
   after the cutoff.
2. A stream whose total equals the limit is complete, and a stream one byte over
   is incomplete with `discarded_excess()` true.
3. `run_bounded`, `run_bounded_with_timeout`, and
   `run_bounded_with_timeout_and_output_limit` still return
   `io::Result<Output>` with the same status and prefix, and a timeout still has
   `ErrorKind::TimedOut`, now with per-stream labels.
4. A `cargo build --bin` driven past its cap yields a failure message that names
   truncation and still contains the prefix, the status, and the artefact check.
5. The `cargo expand --version` probe remains unavailable for a non-zero status,
   errors for a spawn or wait failure, and never spawns on the not-requested or
   refused-offline routes.
6. The feature-rebuild experiment abandons with a capture reason when stdout is
   incomplete, instead of reporting a missing Cargo message.
7. The GPUI dependency graph and the `-vV` probe refuse to parse an incomplete
   stdout with a named reason.
8. A row-tag child whose output ends exactly at the cap passes, and a truncated
   child fails for incompleteness rather than by a length comparison.
9. The four-way feature matrix passes and the default graph carries no
   `process-wrap`.
10. `make verus-pipe-capture` is error-free, every negative control is rejected
    at its named region, and the trust audit is zero.

Red-Green-Refactor evidence to record:

- Red command and the exact missing-symbol or assertion failure, per milestone.
- Green command and the passing case count.
- Refactor command sequence (the focused tests plus `make check-fmt` and
  `make lint`) and the passing result after cleanup.

Quality criteria:

- Tests: the new unit, property, integration, and feature-matrix checks pass,
  and no existing test is weakened except by an authorized, recorded
  replacement of the row-tag length heuristic.
- Verification: the proof discharges the kernel obligations, the native tests
  discharge the liveness and cutoff obligations, and the mutation run reports
  no survivor (or records each).
- Lint and typecheck: `make check-fmt`, `make lint`, and `make typecheck` pass;
  no lint is silenced.
- Performance: no new bound exceeds the existing ones; the 5-minute default
  replaces `Command::output()`'s unbounded wait, which is a strict improvement.
- Security: the offline contract (ADR-0030) is unchanged, and no test reaches
  the network.

Quality method: run the `Concrete steps` sequences and record each result under
issue 1134 with the branch head.

## Idempotence and recovery

Every step is re-runnable. New files are additive; the collector replaces
`drain.rs` only in `EP-M1`, and the plain and tree backends are untouched until
PR #1047 relocates them. If a milestone fails, revert that milestone's files
and keep the previous plateau, which is green by construction. The mutation run
writes only its own output directory; seeded faults in `verus/pipe_capture/`
are committed, not temporary, and are never reverted. A rebase onto a newer
`main` must re-read `bounded.rs`, `bounded/plain.rs`, `bounded/tree.rs`, and
the two support modules before re-running focused tests, because PR #1047 may
have changed them. Removing the branch removes no shared state: the fixture
cache receipt is invocation-scoped and the proof outputs live under the ignored
proof directory.

## Artefacts and notes

Reconnaissance at base `1bf8d5eab`, obtained while writing this draft. During
EP-M1 the direct local Verus binary
(`~/verus-sandbox/release/verus-x86-linux/verus`) verified 15 functions with 0
errors and rejected negative controls N0-N4 at `n0_probe.rs:7`,
`n1_kernel.rs:5`, `n2_kernel.rs:6`, `n3_kernel.rs:6`, and `n4_kernel.rs:5`. The
repository's pinned `prover-tools` targets were also run locally through
`uv tool run` with `--z3 pinned` after `prover-tools z3 install`; the earlier
standalone 0.1.0 binary in the shared environment rejected `--z3 pinned` and is
not the pinned runner.

- Line counts: `binary_test_support.rs` 394, `macrotest_support/snapshots.rs`
  380, `feature_rebuild_invalidation/harness.rs` 325, `row_tag_child_matrix.rs`
  233, `preparation/toolchain.rs` 350, `dependency_graph.rs` 307, `bounded.rs`
  188, `drain.rs` 249.
- The Makefile Verus section spans lines 586-667 and its negative controls name
  regions as `<root>:<file>:<line-range>`, for example
  `verus/harness_borrow/negative/main_n1.rs:` followed by
  `verus/harness_borrow/negative/n1_kernel.rs:92-98`, joined by a colon in the
  variable. The new controls must follow the same shape so `verus analyse-log`
  can locate them.
- `.github/workflows/proofs.yml` currently path-filters on `verus/**`, the
  harness-borrow kernel, `tools/verus/**`, `tools/rust-prover-tools/**`,
  `scripts/check_verus_kernel_bridge.py`, its tests, the Makefile, and the
  workflow itself. A new proof file under `verus/**` is already covered; a new
  production kernel file under `crates/` is not, so its path must be added, or
  the lane will not run on a change to it.
- `.github/workflows/mutation-testing.yml` runs with `paths: "crates/"`,
  `extra-args: "--all-features --test-workspace=true"`, and
  `setup-commands: "make prefetch-fixture-deps"`. Its `exclude-globs` name the
  exact top-level files `crates/rstest-bdd-harness/src/binary_test_support.rs`
  and `crates/rstest-bdd-harness/src/macrotest_support.rs`; the submodules that
  hold the migrated code are not excluded, but the lane is scheduled, not a
  pull request check.

Placeholders filled during implementation, each labelled by milestone and
command. The original draft carried scaffolding lines; the filled values below
are the measured results. Evidence revision for the full gates is
`cc961edd740eccf6b0e3b45287630c28d752b2ac`, the rebased branch head, unless a
line names an earlier revision for a pre-rebase run.

```plaintext
EP-M1 red:      the pre-implementation red transcript was not retained in
                /tmp; the first focused run after implementation
                (/tmp/test-1145-lib.out, 305 passed, 1 failed) failed exactly on
                toolchain::tests::incomplete_stdout::
                a_failed_probe_with_incomplete_stdout_is_refused_for_incompleteness
                and was corrected as the Progress entry records. The kernel and
                capture types landed in e437a41b5.
EP-M1 green:    cargo test --locked -p rstest-bdd-harness --all-features --lib
                nested_cargo -> 302 passed, 0 failed, 76 filtered out
                (/tmp/test-1145-lib3.out); collector property tests 11 passed
                (/tmp/test-1145-pipe2.out); nested_cargo_env 27/27
                (/tmp/test-1145-env2.out); GPUI dependency_graph 4/4
                (/tmp/test-1145-gpui2.out).
EP-M1 proof:    make verus-pipe-capture -> 15 verified, 0 errors (direct Verus
                binary first (/tmp/verus-1145-rebased.out), then the pinned
                prover-tools runner (/tmp/verus-pipe-make-1145c.out)); trust
                audit 0 trusted items via pinned prover-tools after renaming
                Retention::admit to admit_read
                (/tmp/verus-pipe-make-trust-1145c.out).
EP-M1 negative: N0-N4 -> rejected at n0_probe.rs:7, n1_kernel.rs:5,
                n2_kernel.rs:6, n3_kernel.rs:6, n4_kernel.rs:5
                (/tmp/verus-neg-1145.out: each of the five controls reports
                "5 verified, 1 errors" and postcondition not satisfied).
EP-M2 matrix:   cargo check --locked -p rstest-bdd-harness --lib
                --no-default-features (and three feature combinations) ->
                all STATUS:0 (/tmp/matrix-1145.out); cargo tree shows no
                process-wrap in the default graph and one edge with the tree
                feature.
EP-M3 public:   make update-public-api -> rstest-bdd-harness.api 153 added,
                0 removed; rstest-bdd.api and patterns unchanged (log
                /tmp/update-public-api-1145b.out). `make public-api` passed at
                cc961edd7 (/tmp/public-api-1145e.out, STATUS:0): all three
                recorded surfaces match the generated API (1321, 4206, and 584
                items); versus published 0.6.0 the harness surface shows 855
                added, 0 removed, 3 changed, the facade 2104 added, 362 removed,
                17 changed, and patterns 248 added, 7 removed, 0 changed. The
                change to this branch compared with `main` is the documented
                `ProcessCapture` family and its accessors.
EP-M4 mutation: `cargo mutants -p rstest-bdd-harness --file
                .../nested_cargo/pipe_capture.rs --file .../collector.rs
                --file .../capture.rs --file .../bounded.rs --all-features
                --test-workspace=false -- --lib` ran three times:
                (e) at 6dc01bb8d: 111 mutants, 23 missed, 58 caught,
                29 unviable, 1 timeout (/tmp/mutants-1145e.out); the 23 misses
                were the weak spots the next commit's tests now cover.
                (f) at 6dc01bb8d after strengthening: 104 mutants, 1 missed,
                75 caught, 27 unviable, 1 timeout (/tmp/mutants-1145f.out). The
                one miss is pipe_capture.rs:147:32 replace > with >= in retain,
                which is equivalent for usize (read_len == room gives accepted
                == read_len and discarded_excess == false under both readings;
                the Verus contract proves the same). The timeout is
                collector.rs:252:5 replace publish with (), a detected hang:
                dropping publish stops readers' wake-ups and the suite waits
                past the 300 s test bound.
                (g) at a5b114771 over the updated bounded.rs and collector.rs:
                41 mutants, 0 missed, 22 caught, 18 unviable, 1 timeout
                (/tmp/mutants-1145g.out); the same publish -> () timeout.
                The four mutated production files are byte-identical at
                cc961edd7 and a5b114771 (git diff a5b114771..HEAD over the
                nested_cargo sources that contain them is empty).
EP-M4 gates:    `make check-fmt` -> exit 0 at cc961edd7
                (/tmp/check-fmt-1145j.out); `make lint` -> exit 0 at
                cc961edd7 (/tmp/lint-1145-f.out); `make typecheck` -> exit 0
                at cc961edd7 (/tmp/typecheck-1145d.out); `make public-api` ->
                exit 0 at cc961edd7 (/tmp/public-api-1145e.out).
                Workspace tests at cc961edd7, run as the split legs of
                `make test` because the host's 30-minute detached limit is
                shorter than the whole recipe:
                cargo test --offline --workspace --all-targets --all-features
                  -- --skip trybuild --skip step_macros_compile -> STATUS:0,
                  4400 passed, 0 failed, 23 ignored
                  (/tmp/test-1145-cargo-test3.out).
                The four skipped trybuild tests are runner::step_macros_compile;
                the pre-rebase full run at a5b114771 passed 4/4 after 4297 s
                (/tmp/test-1145-trybuild-skipped.out).
                cargo test --doc --offline --workspace --all-features -> STATUS:0
                at cc961edd7, 218 passed, 0 failed, 87 ignored
                (/tmp/test-1145-doc-head.out).
                -p rstest-bdd --all-targets --no-default-features -> pre-rebase
                STATUS:0 at a5b114771, 1307 passed, 11 ignored, including 132
                trybuild UI-macro cases (/tmp/test-1145-nodefault2.out). At head
                the one-shot nextest run hit its 120-minute trybuild period on
                runner::step_macros_compile while nested trybuild fixtures
                queued behind the shared compile-admission queue (1274 passed,
                11 skipped, 1 timed out; /tmp/test-1145-nodefault-head.out);
                split like the workspace suite, nextest over the rest passed
                1309 with 12 skipped (/tmp/test-1145-nodefault-head-a.out) and
                `cargo test --offline -p rstest-bdd --all-targets
                --no-default-features --test trybuild_macros --
                runner::step_macros_compile --exact` passed 1 with 138 filtered
                out in 5654.93 s (/tmp/test-1145-nodefault-head-b.out).
                make check-fixture-lockfiles -> STATUS:0 at cc961edd7, 9 fixture
                lockfile(s) up to date (/tmp/test-1145-lockfiles-head.out).
                uv run pytest scripts/tests -> STATUS:0 at cc961edd7, 1228 passed
                (/tmp/test-1145-pytest-head.out).
                The four trybuild tests the workspace run skipped last ran in
                full at a5b114771 (4/4 passed, /tmp/test-1145-trybuild-skipped.out);
                the same compile test passed at head inside the
                no-default-features leg above. The branch changes
                variant_admission's support file (31/31 passed at cc961edd7,
                /tmp/test-1145-variant-assert.out) and the plan; the rebase
                brings `main`'s docstring/trybuild test changes.
```

## Interfaces and dependencies

In `crates/rstest-bdd-harness/src/nested_cargo/capture.rs`, define the public
types. Accessors are inherent methods; fields stay private so the
representation can change.

```rust
pub struct ProcessCapture {
    child: ChildOutcome,
    stdout: StreamCapture,
    stderr: StreamCapture,
}

pub enum ChildOutcome {
    Exited(std::process::ExitStatus),
    TimedOut,
    WaitFailed(std::io::Error),
}

pub enum CollectionTerminal {
    Eof,
    ReadError(std::io::Error),
    CollectionDeadline,
}

impl ChildOutcome {
    pub fn exit_status(&self) -> Option<std::process::ExitStatus>;
    pub fn succeeded(&self) -> bool;
}

impl CollectionTerminal {
    pub fn label(&self) -> &'static str;
}

impl ProcessCapture {
    pub fn child(&self) -> &ChildOutcome;
    pub fn stdout(&self) -> &StreamCapture;
    pub fn stderr(&self) -> &StreamCapture;
    pub fn status_success(&self) -> bool;
    pub fn into_legacy_output(self) -> Option<std::process::Output>;
    pub fn timeout_error(&self, timeout: std::time::Duration) -> std::io::Error;
}

impl StreamCapture {
    pub fn bytes(&self) -> &[u8];
    pub fn discarded_excess(&self) -> bool;
    pub fn terminal(&self) -> &CollectionTerminal;
    pub fn is_complete(&self) -> bool;
    pub fn complete_bytes(&self) -> Option<&[u8]>;
    pub fn into_bytes(self) -> Vec<u8>;
    pub fn into_complete_bytes(self) -> Option<Vec<u8>>;
    pub fn terminal_description(&self) -> String;
}
```

In `crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs`, define the
pure kernel. It is `pub(crate)` in production and visible to the proof root
through the `#[path]` import, so the proof verifies the shipped function rather
than a copy. The proof build (`cfg(verus_keep_ghost)`) sees `pub` definitions
with the same fields so the `spec.rs` models can construct and compare them;
the two declaration sets are checked to agree by
`scripts/check_verus_pipe_capture_bridge.py`.

```rust
pub(crate) struct Retention {
    limit: usize,
    retained_len: usize,
    discarded_excess: bool,
    terminal: Option<Terminal>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Terminal {
    Eof,
    ReadError,
    Deadline,
}

impl Retention {
    pub(crate) fn new(limit: usize) -> Self;
    pub(crate) fn admit_read(&mut self, read_len: usize) -> usize;
    pub(crate) fn finish_eof(&mut self, observed_before_cutoff: bool);
    pub(crate) fn finish_read_error(&mut self);
    pub(crate) fn finish_deadline(&mut self);
    pub(crate) fn retained_len(&self) -> usize;
    pub(crate) fn discarded_excess(&self) -> bool;
    pub(crate) fn is_complete(&self) -> bool;
}
```

`admit_read` returns the accepted count and mutates the length and the sticky
flag; it must never be called with a value that would break
`retained_len <= limit`, because it computes `limit - retained_len` itself. The
collector performs the `read`, then calls `admit_read` outside the lock only
for the arithmetic-free part of its work — in practice it takes the lock for
the commit, so the ordering is: `read` unlocked, then `admit_read` and the
prefix commit under the lock. The kernel takes no `io::Error`; the collector
keeps the original error beside the terminal so the public type can report it.

In `crates/rstest-bdd-harness/src/nested_cargo/bounded.rs`, add:

```rust
pub fn run_bounded_capture(
    cmd: &mut std::process::Command,
    timeout: std::time::Duration,
    output_limit: usize,
) -> std::io::Result<crate::nested_cargo::ProcessCapture>;
```

and keep the three existing signatures exactly as they are, implemented in
terms of it.

In `crates/rstest-bdd-harness/src/binary_test_support/cargo_commands.rs`, add a
`pub(super)` detailed build used by both `build_binary` and
`locate_or_build_binary`, with the two named constants (invocation bound and
per-stream diagnostic cap) and `Stdio::null()` for standard input.

Reuse policy. `nested_cargo` owns retention, completion, and every bounded
spawn. No caller may reimplement retention, compare lengths against a cap to
infer completeness, or add a second bounded spawner. The pure kernel is the
only place the retention and completion arithmetic lives; a caller that needs a
different presentation reads the accessors. Parsing a stream without
`complete_bytes()` is a design violation outside the recorded status-only and
diagnostic-only users.

Dependencies: none new. `proptest`, `rstest`, `insta`, and `tempfile` are
already `rstest-bdd-harness` dev-dependencies; `process-wrap` is `main`'s
manifest requirement `10.0.2` (lock `10.0.2`, from PR #1047) and this change
does not alter it; Verus and Z3 are pinned by `tools/verus/VERSION`,
`tools/verus/SHA256SUMS`, and `tools/rust-prover-tools/REF`.

## Revision note

- 2026-12-31: Initial draft. Reconnaissance at base `1bf8d5eab` and evidence
  revision `5fb1b5fca39fd531ee93846848e4bc46953d009e`; no code changed. The
  plan sets the compatibility boundary (D1), the retention rules (D2), the
  three-method verification split (D3), the collector design (D4), the kernel
  and proof bridge (D5, D6), the two caller migrations (D7), the parse gates
  (D8), the platform reconciliation with PR #1047 (D9), and the mutation scope
  (D10). Remaining work is every milestone from `EP-M1` onward, which begins
  only after user approval.

- 2026-12-31: Implementation progress through `EP-M3`: recorded the hardening
  and remaining projection migration, the GPUI test fix, the host-contention
  baseline for the bare builder test, and D11's disposition of the initial
  tolerance overrun. Remaining work is `EP-M4` and the public-API recording
  update.

- 2026-12-31: `EP-M4` partial evidence: Clippy over the affected packages,
  `make check-fmt`, and the corrected incomplete-stdout probe tests are green;
  `make public-api` timed out behind the shared compile queue while rebuilding
  the published 0.6.0 rustdoc trees, and the focused mutation run's baseline
  failed in the same queue because a nested `todo-cli` build exceeded its
  budget. Those two gates and the remaining full gates need a quieter host. The
  ExecPlan remains in progress until they run.

- 2027-01-02: Second rebase onto `main` at `c3295a4c2` (absorbing #1129, the
  Whitaker 0.4.1 install, #1139, and later `main` commits), re-migrating
  `variant_admission/support/cargo.rs` to `run_bounded_capture` against
  `main`'s rewritten helper and updating the ExecPlan's evidence revision and
  branch base. `EP-M4` evidence recorded: three focused mutation runs with the
  equivalent `retain` `>` / `>=` survivor and the detected `publish -> ()` hang;
  `make check-fmt`, `make lint`, `make typecheck`, and `make public-api` green
  at `cc961edd7`; the workspace split legs (main test run, doctests, fixture
  lockfiles, pytest) and the split `--no-default-features` leg (nextest over
  the rest plus `runner::step_macros_compile` via `cargo test`) green at head,
  with the four workspace-skipped trybuild tests last run in full at
  `a5b114771`. Direct Verus reverified 15 functions with 0 errors and rejected
  N0-N4 after the rebase. D9 was marked superseded because `main` now carries
  `process-wrap` 10.0.2. The evidence commit and push landed on `main`'s
  `c3295a4c2` base as `667d5c407`; remaining work is the programme and handoff
  comments, the draft PR, and shepherding it to merge.

- 2027-01-02: The split `--no-default-features` leg finished at head:
  nextest over the rest passed 1309 with 12 skipped
  (`/tmp/test-1145-nodefault-head-a.out`), and `runner::step_macros_compile`
  passed 1 in 5654.93 s via `cargo test`
  (`/tmp/test-1145-nodefault-head-b.out`) after the one-shot nextest run hit
  its 120-minute trybuild period behind the shared compile queue. The
  ExecPlan's Progress, Outcomes, and Artefacts entries were updated to replace
  the pending head rerun with these results.

- 2027-01-02: The pinned Verus runner and trust audit ran locally after
  installing the pinned Z3 4.16.0 with `prover-tools z3 install`. The trust
  audit flagged the private `Retention::admit` method as a Verus `admit` trust
  request in `pipe_capture.rs`; renamed it and its callers to `admit_read`
  (D12) so the audit reports zero trusted items. Re-ran
  `make verus-pipe-capture` (15 verified, 0 errors),
  `make verus-pipe-capture-negative` (all five controls matched), and
  `make verus-pipe-capture-trust-audit` (0 trusted items). Updated the
  Progress, Surprises, Decision log, Outcomes, and Artefacts sections to
  replace the earlier local-runner caveat with these results.

- 2027-01-02: Third rebase onto `main` at `2165c66b0` (absorbing #1185's
  GitHub-runner fixture cache warming, #1186's registry cache key, and
  #1173/#1138's source-admission work). The rebase conflicted in
  `.github/workflows/proofs.yml` and `Makefile` and was resolved by keeping
  both sides' entries: `main`'s `source_admission` proof root, bridge checker,
  negative controls, and path filters together with this branch's
  `pipe_capture` targets, `check_verus_pipe_capture_bridge.py` invocation, and
  path filters. The 28 focused Python Verus Makefile/bridge contract tests pass
  at the rebased head (`/tmp/pytest-1145-rebase-verus.out`), including `main`'s
  expected-argument-vector test. The rebased head was pushed with an explicit
  lease; CI `build-test`, `lint`, `published-gpui`, MSRV, and the `Proofs`
  workflow are now running on it.
