# Use supervised Cargo builds and complete bounded registry dumps in `cargo-bdd`

This execution plan (ExecPlan) is a living document. The sections `Constraints`,
`Tolerances (exception triggers)`, `Risks`, `Progress`,
`Surprises & discoveries`, `Decision log`, `Outcomes & retrospective`,
`Conformance basis`, and `Verification plan` must be kept up to date as work
proceeds.

Status: IN PROGRESS

Branch:
`issue-1146-use-supervised-cargo-builds-and-complete-bounded-registry-dumps-in-cargo-bdd`

Issue: [issue 1146](https://github.com/leynos/rstest-bdd/issues/1146).

Prerequisite: [issue 1145](https://github.com/leynos/rstest-bdd/issues/1145)
(harness stream completeness), session
`https://lody.ai/leynos/sessions/ccf25537-26e4-47d1-9c08-9258d99a1a36`.

## Purpose / big picture

`cargo-bdd` builds the workspace's integration-test targets and runs each
resulting binary with `--dump-steps` to collect the registry that its `steps`,
`unused`, `duplicates`, and `skipped` subcommands report. Today that collection
runs three separate, unsupervised child processes
(`crates/cargo-bdd/src/registry/mod.rs`): `MetadataCommand::exec()` for
workspace metadata, a handwritten spawn/read/kill/wait loop for each
`cargo test --no-run --message-format=json` target build, and
`Command::output()` for each test binary, followed by an unbounded
`serde_json::from_slice` of the binary's whole stdout.

The consequence is that `cargo-bdd` cannot tell a complete stream from a
capped, interrupted, or timed-out one. A descendant that inherits a build's or
binary's pipe write ends, a build that emits more than a memory budget can
hold, or a binary that prints a valid JSON prefix and then hangs its own output
all look to `cargo-bdd` like a finished run: the JSON prefix is accepted, or
the process blocks until the executor's outer timeout with no diagnostic.

After this change, all three paths route through the harness supervisor that
issue 1145 extends (`rstest_bdd_harness::nested_cargo`). Structured output is
parsed only after the supervisor certifies that the required stream reached
clean EOF with no discarded bytes, and every registry dump is admitted against
checked per-stream, per-record, and aggregate byte and entry budgets before it
changes the accepted registry. A refused dump aborts the whole listing; the two
existing warning-and-skip cases (an ordinary failed target build and an
unsupported `--dump-steps` flag) remain successful omissions.

Observable success without reading internals:

```plaintext
cargo-bdd steps                                         # unchanged listing
# a fake binary writes a valid JSON object then 9 MiB of trailing bytes
cargo-bdd steps                                         # non-zero, names the binary and the stream bound,
                                                        # stdout is empty (no partial registry)
# a fake binary prints an unrecognized --dump-steps diagnostic but is killed by a descendant-held pipe
cargo-bdd steps                                         # non-zero; the retained prefix does not authorize a skip
```

## Constraints

Hard invariants. Violation requires escalation, not a workaround.

- **Use #1145's completeness contract.** Process lifetime and capture belong to
  `rstest_bdd_harness::nested_cargo`. `cargo-bdd` must not add a local
  supervisor, a parallel pipe drainer, or its own process-tree termination.
  Never infer EOF from exit status or from captured length; use the shared
  completeness predicate.
- **One Cargo JSON parser.** Cargo protocol parsing stays in `cargo_metadata`
  and Serde. The `cargo-bdd` adapter owns byte framing and error classification
  only; it must not reimplement Cargo's message schema.
- **Metadata lookup unchanged.** Keep the current `MetadataCommand` command
  line, environment, working directory, and target-directory semantics (full
  dependency resolution, no `--no-deps`); only the capture route changes.
- **Selective and isolated environment unchanged.** Keep package/target
  selection (workspace members, `TargetKind::Test`, dedupe, sorted executable
  paths) and the build's filtered coverage environment
  (`build_child_env(..., ProfileDestination::ChildScratch)`).
- **Bounds are internal.** Limits are named internal defaults sized from
  measured representative inputs, never a user-facing option. They live in one
  place and are injectable for small boundary inputs in tests.
- **Refuse, never publish partially.** A hard failure anywhere in collection
  aborts the listing and leaves report stdout empty; `write_listing` stays the
  publication boundary. A valid JSON prefix of an incomplete stream is never
  accepted. Unknown fields in a complete dump stay ignored (forward
  compatibility) and entry ordering and duplicates are preserved.
- **Two warning-and-skip cases stay.** An ordinary failed target build (non-zero
  exit with complete streams) warns and is skipped; a binary that exits
  non-zero with complete stderr matching the unsupported-`--dump-steps` matcher
  during a complete invocation warns and is skipped. An apparently matching
  retained prefix must never authorize a skip.
- **Floor and feature direction.** `cargo-bdd`'s declared floor stays
  `rust-version = "1.89"`; the workspace floor stays `1.88`. Any feature change
  is qualified under [#1115](https://github.com/leynos/rstest-bdd/issues/1115):
  CLI-facing dependencies stay directed from `cargo-bdd` to the library, not
  the reverse, so the library's floor does not move.
- **No dependency increase in `cargo-bdd`'s normal graph beyond enabling an
  existing opt-in feature.** Enabling `nested-cargo-process-tree` on
  `cargo-bdd`'s dependency on `rstest-bdd-harness` brings `process-wrap` (9.1.1
  in the lockfile, floor 1.87) into `cargo-bdd`'s graph only.
- **Coordinate #997 / PR #1047.** Windows tree termination and the
  successful-leader rule stay owned by the harness's existing `process-wrap`
  integration; do not reimplement them here.
- **Code quality.** No Rust file over 400 lines (split by cohesion), module
  `//!` docs, Rustdoc on public items, en-GB-oxendict prose, custom diagnostics
  on every assertion, no `unsafe`, no gate suppression.

## Tolerances (exception triggers)

Comparison base is `1bf8d5eab` (the branch point on `main`). ExecPlan files are
excluded from all size budgets. Survey of comparable work: the issue names
`crates/cargo-bdd/src/registry/mod.rs` (400+ lines with tests), the CLI tests
under `crates/cargo-bdd/tests/cli/`, and the harness; no earlier ExecPlan in
`docs/execplans/` sizes this exact crate, so budgets are set from the file
inventory below and include contingency.

- Code (Rust sources and tests outside the ExecPlan): more than 1,800 net lines,
  or more than 40 files changed - stop and escalate.
- Configuration (`Cargo.toml`, `Cargo.lock`, workflows, Makefile): more than
  200 net lines - stop and escalate.
- Documentation (guides, ADRs, comments outside the ExecPlan): more than 400 net
  lines - stop and escalate.
- Dependencies: any new external crate not already in the workspace lockfile -
  stop and escalate.
- Prerequisite: if #1145 has not published a usable supervisor API (per-stream
  outcome, completeness predicate, bounded capture for arbitrary commands) on a
  commit reachable from `origin`, stop and escalate with the gap; do not
  substitute a local supervisor.
- Iterations: if a gate fails three times after distinct fixes, stop and
  escalate with the logs.

## Risks

- **Prerequisite not yet landed.** #1145 is being implemented concurrently in
  its own worktree (branch
  `issue-1145-make-the-harness-distinguish-complete-process-output-from-capped-or-interrupted-capture`).
  Mitigation: keep the registry-admission work (pure, testable, Kani-provable)
  independent of the harness; integrate the process paths as a separate
  milestone on top of #1145's commit once published, and record the exact
  commit stacked on.
- **Build-message parser semantics.** `cargo_metadata::Message::parse_stream`
  turns any unparsable line, including invalid JSON in a known record, into
  `Message::TextLine`, hiding malformed build messages. Mitigation: a bounded
  newline-record adapter that deserializes known JSON records directly into
  `cargo_metadata::Message` with Serde and rejects malformed JSON or invalid
  known records, while still ignoring ordinary non-JSON text.
- **Metadata size grows with dependency graph.** A large workspace can emit
  many megabytes of JSON. Mitigation: measure representative inputs, set the
  metadata cap as a power-of-two multiple of the observed maximum, check the
  selected line's byte length before decoding, and parse via
  `MetadataCommand::parse`.
- **Time budget of `cargo test --no-run` in CI.** The 5-minute default bound may
  be exceeded by a cold or queued build. Mitigation: the existing `cargo-bdd`
  build already runs the same build under the harness's per-command timeout;
  use the harness's standard invocation deadline as the plan directs, and
  confirm on a contended host that the CLI suite's timed tests are prepared
  before they run (`make prepare-nested-fixtures`).
- **Shared compile admission is contended on this host.** Builds queue.
  Mitigation: allow for queue time in timeouts; never bypass admission.

## Progress

- [x] (2026-12-30) Branch renamed, Lody session titled, issue comment posted
      with the session link.
- [x] (2026-12-30) Surveyed `crates/cargo-bdd/src/registry/mod.rs`,
      `crates/cargo-bdd/src/cli.rs`, `crates/rstest-bdd-harness/src/nested_cargo/`,
      the minimal CLI fixture, and the #1145 issue plan (which names the
      intended `run_bounded_capture` / `complete_bytes()` API shape). Sent a
      coordination message to the #1145 session requesting its public API.
- [x] (2026-12-30) Measured baseline inputs (below). Created this ExecPlan.
- [x] (2026-12-31) M1/M2 pure half: `registry/admission.rs` (checked
      all-or-nothing byte/entry budget), `registry/dump.rs` (RawValue
      preflight measuring each entry before owned decode),
      `registry/decode.rs` (completeness gate, bounded Cargo-message and dump
      decoders), `registry/limits.rs`, and `registry/capture.rs` seam.
      `serde_json` `raw_value` enabled on the cargo-bdd dependency only. 31
      `registry` unit tests pass at checkpoint `520bada60` (proptest cases
      included; Kani harness split into `registry/admission_kani.rs`).
- [x] (2026-12-31) M3: Migrated all three process paths onto #1145's
      supervisor, stacked on `ea6156ca0` (then `d43ff70c9`, `59f30cacf`; the
      harness's 5-minute default bound is not yet re-exported, so
      `registry::INVOCATION_TIMEOUT` names the same 300 s value). Metadata,
      builds, and dumps now run through `run_bounded_capture`; only
      `complete_bytes()` authorizes a decode; the two warning-and-skip cases
      are preserved; every dump is preflighted, admitted atomically against
      checked cumulative budgets, decoded, and merged. `registry/collector.rs`
      was split into `collector/{build,stream}.rs` to stay under the 400-line
      budget. 41 `registry` unit tests pass.
- [x] (2026-12-31) M4 partial: boundary tests with fake `cargo` and fake test
      binaries, the multi-dump admission proptest, the 49-mutant survey (47
      caught) of the
      pure modules, `make check-fmt`, `make markdownlint`, `make spelling`,
      `make nixie`, and `make lint` (Clippy, rustdoc, Whitaker, Python linters)
      pass on the pushed branch. Clippy, Whitaker and rustdoc fixes from that
      run are committed as checkpoints. The draft pull request is open at
      `#1156`, based on the #1145 branch head.
- [x] (2026-12-31) M4 partial: `make typecheck` exit 0 (workspace
      `cargo check` with warnings denied and ty over the Python targets).
- [ ] (2026-12-31) `make test` attempt 1 (`/tmp/1146-gate-test.out`) compiled
      the workspace and reached `prepare-nested-fixtures`, where
      `cargo-bdd::cli preparation::nested_fixture_preparation` failed at the
      nested `cargo bdd steps` 300 s wall-clock bound while its `cargo test
      --no-run` waited behind 130–220 shared compile-admission requests (queue
      still 67 ahead at the timeout). The same bound is the harness's
      `CHILD_TIMEOUT`; the failure is host admission starvation (the recorded
      baseline in the project notes), not a code regression. The fixture build
      was warmed directly with the identical cargo invocation (4 m 38 s), after
      which the preparation target passes (`nested_fixture_preparation` 87 s).
      The next full `make test` run resumes on the warmed tree.
- [ ] (2027-01-01) `make test` attempt 2 (`/tmp/1146-gate-test2.out`) after
      all seven preparation tests passed (`/tmp/1146-prepare-fixtures-retry5.out`,
      15,689 s under queue depths of 100–220). The nextest leg ran 4,105 tests:
      4,027 passed, 22 skipped, and `rstest-bdd::trybuild_macros
      runner::step_macros_compile` timed out at the local profile's 120-minute
      period (`TIMEOUT [7200.007s]`). Its nested `cargo` builds never
      compiled (`Compiling` absent from the capture; 96 dep-info files only),
      so the bound was spent in compile admission, matching the recorded
      host-contention baseline for this test and the #1145 session's own run
      (`/tmp/test-1145-full4.out`: `step_macros_compile` hit its bound there
      too). The doctest, no-default, fixture-lockfile and pytest legs did not
      run because nextest aborts the target on the first failure.
- [x] (2027-01-01) #1115 graph qualification evidence. The branch's eight
      crates were packaged with #1115's `release_stage.package_train` into a
      scratch candidate
      (`/tmp/1146-qualify/pkg-branch`, `/tmp/1146-qualify/candidate`) and run
      through #1115's CLI case (`release_cli.run_cli_case`, graph only, floor
      1.89) from its unmerged PR #1162 tooling. Verdict: `fail graph`, with the
      single offender `cargo-platform 0.3.5 (1.97)` via `cargo-bdd 0.7.0 ->
      cargo_metadata 0.23.1`; the resolver-3 control passes at
      `cargo-platform 0.3.2`. The identical failure and package set occur for a
      candidate packaged from the #1145 branch base `6dc01bb8d` (and #1115's
      ExecPlan records the same pre-existing violation on `main`), so it is
      the #1115 floor fix not yet being landed, not this branch's feature
      change. Combining this branch with the #1115 branch in a detached scratch
      merge (`/tmp/1146-qualify/combined`, commit `5013d7064`) makes both the
      resolver-2 verdict and the resolver-3 control pass with zero offenders,
      with `process-wrap 9.1.1`, `serde_json 1.0.158`, `cargo_metadata 0.23.1`
      and `cargo-platform 0.3.2` active and the packaged manifest carrying
      `features = ["nested-cargo-process-tree"]` and
      `features = ["raw_value"]`. A direct `cargo +1.88.0 check --locked
      --workspace --exclude cargo-bdd --lib --bins` remains queued.
- [x] (2027-01-01) The `make test` legs after nextest were run individually
      after the aborted attempt 2: the workspace doctests
      (`cargo test --doc --offline --workspace --all-features`,
      `/tmp/1146-leg-doctest2.out`) exited 0 (the earlier unlogged-exit run
      `/tmp/1146-leg-doctest.out` produced the same 15 crate summaries);
      `cargo test --doc -p cargo-bdd --all-features` reports no library target
      because `cargo-bdd` is binary-only; `make check-fixture-lockfiles` exited
      0 with 9 fixture lockfiles up to date (`/tmp/1146-leg-lockfiles.out`);
      and `uv run pytest scripts/tests` ran 1,042 tests, all passing, exit 0
      (`/tmp/1146-leg-pytest.out`). The no-default-features preparation and
      nextest leg remains.
- [x] (2027-01-01) Workspace 1.88 floor check (`/tmp/1146-floor-188.out`):
      `cargo +1.88.0 check --locked --offline --workspace --exclude cargo-bdd
      --lib --bins` with `RUSTFLAGS="-D warnings -Clink-arg=-fuse-ld=mold"`
      finished in 8 m 17 s with exit 0. Combined with the earlier
      `cargo +1.89.0 check --locked -p cargo-bdd --bins` (exit 0), both CI
      MSRV legs pass on this tree. Each declared floor's active dependency
      graph was also audited with #1115's `release_metadata.too_new_active`
      over the locked workspace metadata: no offender at 1.89 for
      `cargo-bdd` (210 active packages, including `process-wrap 9.1.1` and
      `cargo_metadata 0.23.1`), and no offender at 1.88 for any of the seven
      library/adapter roots (30 to 175 active packages each).
- [x] (2027-01-01) Collector-module mutation survey
      (`/tmp/1146-mutants-collector.out`, `collector.rs`, `collector/build.rs`,
      `collector/stream.rs`): 57 mutants generated; 11 caught, 3 missed, 43
      unviable because the survey ran under `RUSTFLAGS="-D warnings"` and
      mutants leaving unused bindings or imports fail to compile. The three
      survivors were `collector.rs::parse_metadata` `>` against `==` and `>=`,
      and `Collector::admit`'s `DumpCost` `bytes` field deletion. Two tests now
      kill them: `metadata_line_exactly_at_the_limit_is_accepted`
      (`collector/boundary_tests.rs`), which accepts a line at the exact limit
      and refuses it one byte over, and
      `an_over_budget_dump_is_refused_before_its_typed_decode`
      (`collector/admit_tests.rs`), which supplies a dump that both exceeds the
      byte budget and fails typed decode and asserts the wire-byte refusal
      wins. A targeted rerun (`-F 'parse_metadata|Collector::admit'`) gives 4
      caught and 2 unviable. `cargo test -p cargo-bdd --bin cargo-bdd` gives 89
      passed (46 `registry` tests); Clippy, rustfmt and Whitaker are clean.
- [x] (2027-01-01) Rebased onto the updated #1145 branch head `566687f3d`,
      which added its own lint, rustdoc-link and capability-filesystem fixes
      for the harness files this branch had also patched. Replaying only the
      commits after the merge base `997aa20c7`, every conflict was in a
      #1145-owned file (`nested_cargo/{bounded,collector,capture}.rs`, the
      harness capture tests, `localization_poison.rs`, `outline_case_names.rs`,
      `failure_capture.rs`, `test_verus_pipe_capture_makefile_contract.py`), and
      each was resolved by taking #1145's version (D7). The rebased cargo-bdd
      and ExecPlan files are byte-identical to `2e76d48e0`. The pull request
      base conflict is cleared; its diff from the #1145 head is the cargo-bdd
      registry change, the developers' guide sentence and this ExecPlan.
- [x] (2027-01-01) The no-default-features `make test` leg ran on the rebased
      tree (`219b08721`): `make prepare-nested-fixtures PREPARE_FLAGS="-p
      rstest-bdd --all-targets --no-default-features"` exited 0 (3 preparation
      tests, 1,904 s), then `cargo nextest run --profile local --offline -p
      rstest-bdd --all-targets --no-default-features` exited 0 with 1,260
      tests run, 1,260 passed and 11 skipped (`/tmp/1146-leg-nodefault.out`).
      `cargo test --offline -p cargo-bdd --bin cargo-bdd` on the same tree gave
      89 passed (`/tmp/1146-rebased-test.out`), and Clippy for `cargo-bdd`
      exited 0 (`/tmp/1146-clippy-rebased.out`).
- [x] (2027-01-01) CodeScene review of the pull-request delta
      (`cs delta <#1145 head> HEAD --output-format json`) reported five new
      findings across the added cargo-bdd files, and the pull-request CodeScene
      check had failed on the same set. `cs review` on each file reproduced
      them: `decode.rs` Bumpy Road in `decode_test_binaries`,
      `collector/build.rs` Excess Number of Function Arguments,
      `collector/boundary/support.rs` String Heavy Function Arguments,
      `collector/aggregate_tests.rs` Code Duplication in the step and scenario
      strategies. Fixes: `decode.rs` splits line classification
      (`classify_message_line`, `MessageLine`) from message decoding
      (`decode_message_line`); `build.rs` groups the shared build inputs in
      `BuildContext` and the package/target/subject triple in
      `TargetSelection`; `support.rs` takes `impl AsRef<str>` for script body
      text only; `aggregate_tests.rs` uses one `entry_strategy` helper returning
      a boxed strategy. `cs delta` now emits zero bytes, and the `cargo-bdd`
      tests (89 passed), Clippy, rustfmt and rustdoc pass.
- [x] (2027-01-01) CodeRabbit `--agent` review of the branch against the
      #1145 head reported six findings; all were actioned. The major one gated
      `boundary` with `#[cfg(all(test, unix))]` so the Unix-only support
      module is not compiled on Windows. Three correctness and observability
      findings were fixed: `decode_message_line` now validates an
      unknown-reason record as complete JSON before ignoring it
      (`validate_ignored_record`, so a truncated `{"reason":"future-kind",` is
      malformed, with `a_truncated_unknown_reason_record_is_rejected`); the
      failed-build skip requires complete stderr
      (`complete_stderr_or_incomplete`, with
      `a_failed_build_with_incomplete_stderr_aborts_instead_of_skipping`); and
      `run_supervised` opens a `cargo_bdd.registry.child` span recording phase,
      timeout and stream limit only. The pipe-draining padding records in
      `boundary_tests.rs` now close their JSON. The two ExecPlan edits changed
      the overflow example to 9 MiB of trailing bytes (above the 8 MiB stream
      cap) and replaced a first-person pronoun. `cargo-bdd` tests are now 91
      passed; Clippy, rustdoc, `make check-fmt`, `make markdownlint` and
      `cs delta` are clean. The new stderr test pushed `boundary_tests.rs` to
      425 lines, which Whitaker's 400-line `module-max-lines` gate rejected,
      so the metadata-phase cases moved to
      `collector/metadata_boundary_tests.rs` (96 lines), leaving
      `boundary_tests.rs` at 341 lines with the same 91 tests passing. The
      `boundary` and `boundary_tests` declarations are now
      `#[cfg(all(test, unix))]`, and `build_arm` uses `let _ = writeln!(...)`
      instead of `.expect()` so the test helper no longer trips
      `clippy::expect_used`.
- [x] (2027-01-01) Hosted pull-request CI on the stacked base ran for the
      empty dispatch commit `f4fbde1e4` (run `53121704181`) and is green:
      `changes`, `lint`, both `MSRV` legs (`1.88.0`, `1.89.0`), both Windows
      and the Linux `build-test (… default features)` lanes, and
      `published-gpui` all succeeded; the `published-gpui` and `lint` skip
      rows are the config-only duplicates. The Linux lane ran the full
      `make test` including the previously timed-out `step_macros_compile`,
      which confirms the local timeout was host compile-admission starvation.
      `make lint` and `make typecheck` also exited 0 on `e09e1e317`
      (`/tmp/1146-wrap.out`, `/tmp/1146-typecheck.out`), and the pull request's
      CodeScene check passes.
- [x] (2027-01-01) Targeted mutation survey of the review-fix functions
      (`/tmp/1146-mut-cr.out`, snapshot in `/tmp/1146-mut-cr-outcomes/`, at
      `8b684b13c`): filter
      `decode_message_line|validate_ignored_record|complete_stderr_or_incomplete|classify_build|classify_message_line|parse_metadata|Collector::admit`
      over `cargo-bdd` registry tests picked 22 in-scope mutants; 20 were
      caught and 2 were unviable (the `Ok(Default::default())` body
      replacements for `parse_metadata` and `classify_message_line`, which
      leave their parameters unused under `-D warnings`), with 0 missed and 0
      timeouts. `cargo-mutants` 27.1.0 also emitted eight unrelated
      struct-field mutants from `rstest-bdd-macros` and `rstest-bdd-server`
      because its `visit.rs` pushes `Genre::StructField` mutants without
      consulting `allows_mutant` (`--re`); those are outside this branch's
      scope and are excluded from the survey figures.
- [x] (2027-01-01) The #1145 branch was rebased onto `main` (`4ba7d0610`), so
      its head moved from `566687f3d` to `6dc01bb8d`. Our 30 exclusive commits
      were replayed with `git rebase --onto` onto `6dc01bb8d`; the replayed
      tree differs from the previous one only by the new base's changes
      (the public-API documentation scope commit and #946's `cap_std` work),
      and our own cargo-bdd, ExecPlan and developers' guide delta is
      byte-identical. Pushed with `--force-with-lease` bound to the previous
      head `c791314bd`, and PR #1156 is `MERGEABLE` against the new base.
- [x] (2027-01-01) After the second rebase onto `6dc01bb8d` (commit
      `08157a659`), the full `make lint` gate exited 0 in 49 minutes under a
      contended admission queue (`/tmp/1146-postrebase-lint.out`: Clippy with
      `-D warnings`, rustdoc with `--cfg docsrs -D warnings`, the Whitaker
      Dylint suite, the Python linters and the ten script checks), as did
      `make check-fmt`, `make markdownlint`, `cargo test --offline -p
      cargo-bdd --bin cargo-bdd` (91 passed) and `cargo clippy --offline -p
      cargo-bdd --all-targets --all-features -- -D warnings`. The PR
      description was refreshed with the new base, the 91-test count, the
      review-fix evidence and the new local gate results.
- [x] (2027-01-01) `make typecheck` exited 0 on the rebased tree
      (`f434496b6`, `/tmp/1146-postrebase-typecheck.out`, 22 minutes under
      the contended admission queue), so both workspace-wide Rust gates
      (`make lint`, `make typecheck`) have been re-run on the current base.
- [x] (2027-01-01) The #1145 branch was rebased onto `main` (`dd0e0277e`) and
      pushed as `8768d64f1`, carrying main's recent wins (#997's process-wrap
      10.0.2 and #946's `cap_std` work). Our 33 exclusive commits were replayed
      with `git rebase --onto 8768d64f1 6dc01bb8d`. Two harness fix-up commits
      from the earlier stack became redundant: `dc8c69f5a` was dropped as
      already upstream, and `a04f698f5` (removing `StreamCapture` from an
      import for a rustdoc link) is superseded because the new `bounded.rs`
      uses `StreamCapture` in `collect_after_stop`; dropping it leaves every
      harness file identical to `8768d64f1`. The final delta is the 20
      cargo-bdd files, the developers' guide sentence and this ExecPlan.
- [x] (2027-01-01) On the `8768d64f1` base (commit `b62caeb1e`),
      `cargo test --offline -p cargo-bdd --bin cargo-bdd` passed 91 tests,
      `cargo clippy --offline -p cargo-bdd --all-targets --all-features -- -D
      warnings` exited 0 (`/tmp/1146-rebase8768-clippy.out`), and `cs delta
      8768d64f1 HEAD --output-format json` was empty. The pull request
      description now names the new base. The full workspace gates will be
      re-run after the final retarget onto `main`, since #1145 owns those
      files and is still moving.
- [x] (2027-01-02) The Lody wait fired when the #1145 branch moved to
      `667d5c407` (rebased onto `main` through `c3295a4c2`, including #1139
      and #1185). The 34 commits were replayed with `git rebase --onto
      667d5c407 8768d64f1` without conflict (the core harness capture files
      are unchanged between the two #1145 heads), pushed with
      `--force-with-lease` bound to `a2074cc41`, and PR #1156 is again
      `MERGEABLE` (head `be543bfad`, base `667d5c407`). On the new base,
      `cargo test --offline -p cargo-bdd --bin cargo-bdd` passed 91 tests
      (`/tmp/1146-rebase667d-test.out`) and `cs delta 667d5c407 HEAD` was
      empty.
- [x] (2027-01-02) The wait fired again when #1145 added `3b89a8822` (an
      ExecPlan-only commit recording its split no-default-features leg). The
      35 commits were replayed onto `3b89a8822` with `git rebase --onto
      3b89a8822 667d5c407`, pushed with `--force-with-lease` bound to
      `cffe3e001`, and PR #1156 is `MERGEABLE` (head `b410702f5`, base
      `3b89a8822`). The only source change between the two #1145 heads is
      the #1145 ExecPlan; the `cargo-bdd` delta is unchanged.
- [x] (2027-01-02) PR #1187 is now open for #1145 (draft, base `main` at
      `63fc5c5a1`, head `3b89a8822`, `MERGEABLE`/blocked on required checks).
      PR #1156's description now names #1187 as the prerequisite pull request.
      A Lody wait `issue-1146-wait-1187-merged` (id
      `0269c779-90af-44dd-a7d2-14bc89b3a64c`) resumes this session when #1187
      merges or closes, or when the #1145 branch moves past `3b89a8822`; a
      coordination message also asks the #1145 session to ping the landing
      SHA.
- [x] (2027-01-02) The wait fired when #1187 added `a28f8904b` (clearing
      three CodeScene advisory findings in the #1145 diff). The 37 commits
      were replayed onto `a28f8904b` with `git rebase --onto a28f8904b
      3b89a8822` (clean), pushed with `--force-with-lease` bound to `88c438a37`
      (head `337b4e330`), and PR #1156 is `MERGEABLE` against the new base.
      `main` also moved to `660fd3002` (#1186), which #1187 will pick up on
      its next rebase.
- [x] (2027-01-02) #1187 was rebased onto `main` at `2165c66b0` (including
      #1138/#1173) and added `f3457c225`, `f66d19479`, `11740d0a0` and the
      plan record `cbecc7950`; the only harness change is renaming
      `Retention::admit` to `admit_read` (no API change for cargo-bdd). The 38
      commits were replayed onto `cbecc7950` with `git rebase --onto
      cbecc7950 a28f8904b` (clean), pushed with `--force-with-lease` bound to
      `27aa7e7b4` (head `612ab211c`), and PR #1156 is `MERGEABLE`. #1187 is
      still draft; its `lint` check is pending and its other checks pass.
- [ ] M4 remaining: the pull request is still a draft stacked on #1187; it
      must be retargeted onto `main`, rebased, marked ready once #1187 merges,
      then merged under `$pr-babysitting`. The #1115 qualification re-run also
      waits on #1115 landing.

## Deliverable inventory

- Production owner: `crates/cargo-bdd/src/registry/` (`collector.rs` plus
  `collector/{build,stream}.rs`, `decode.rs`, `dump.rs`, `admission.rs`,
  `limits.rs`); the shared supervisor stays in
  `crates/rstest-bdd-harness/src/nested_cargo/`.
- Removed: `mod.rs`'s unsupervised `collect_registry` spawn/read/kill/wait
  loop, `parse_cargo_messages`, `build_test_target`,
  `collect_registry_from_binary`, `handle_binary_execution_failure`,
  `handle_binary_execution_stderr`, and the local `capture.rs` seam.
- Retained: `parse_registry_dump` (lenient Serde decode, unknown fields
  ignored), `is_unrecognized_dump_steps`, `extract_test_executable`,
  `RegistryDump::merge` (ordered append), and package/target selection.
- Migrated callers: the only caller of `collect_registry` is
  `cli::write_listing`; its publication contract is unchanged.

## Baseline inventory and measurements

Recorded at `1bf8d5eab` on Linux x86-64, 2026-12-30, with the checkout's pinned
nightly toolchain.

### Process paths

| Path     | Command                                                                                                                                            | Environment                                    | Outcome rule today                                                                                                         |
| -------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Metadata | `MetadataCommand::new().exec()` → `cargo metadata --format-version 1`, first line starting `{`                                                     | inherited                                      | non-zero or unparsable → error                                                                                             |
| Build    | `nested_cargo::cargo_command(build_child_env(..., ChildScratch), ".")` + `test --no-run --message-format=json --all-features --package P --test T` | filtered, coverage redirected to child scratch | message parse error → kill + error; non-zero exit with complete streams → warn + skip                                      |
| Dump     | `Command::new(bin) --dump-steps` with `RSTEST_BDD_DUMP_STEPS=1`                                                                                    | inherited + that variable                      | non-zero exit → unsupported-flag matcher warns + skips, else error; success → `serde_json::from_slice(stdout)` (unbounded) |

### Measured wire sizes

| Input                                                                      | Bytes stdout | Bytes stderr | Notes                                                 |
| -------------------------------------------------------------------------- | ------------ | ------------ | ----------------------------------------------------- |
| `cargo metadata` on this workspace (348 packages, 16 members)              | 1,626,494    | 0            | largest package record 51,713 B (`tokio`)             |
| `cargo metadata` on `crates/cargo-bdd/tests/fixtures/minimal`              | 731,343      | 0            |                                                       |
| Minimal fixture `cargo test --no-run --message-format=json` (246 messages) | 208,687      | 0            | largest line 1,273 B                                  |
| `diagnostics_fixture --dump-steps` (real binary)                           | 1,797        | 0            | 2 steps, 3 scenarios, 2 bypassed; largest entry 338 B |
| `unsupported_dump_steps --dump-steps`                                      | 0            | 30           | `error: Unrecognized option: 'dump-steps'`, exit 101  |

Estimated cumulative dump for this workspace, from static counts of test step
definitions and scenarios: 945 step definitions (about 200 B each) and 428
scenarios (about 500 B each with bypassed records) is roughly 0.35 MB, more
than two orders of magnitude below the aggregate byte budget.

### Limits (frozen)

Per-invocation bounds are four times the observed maximum, rounded up to a
power of two; aggregate bounds are floored so a consumer workspace larger than
this repository is not refused for being large (see `Decision log` D3).

| Limit (`registry/limits.rs`) | Value   | Basis                                                                     |
| ---------------------------- | ------- | ------------------------------------------------------------------------- |
| `STREAM_BYTES`               | 8 MiB   | 4 × 1,626,494 B ≈ 6.51 MB → 8 MiB (also bounds the metadata document)     |
| `RECORD_BYTES`               | 256 KiB | 4 × 51,713 B = 206,852 B → 256 KiB (one build-message line or dump entry) |
| `REGISTRY_BYTES`             | 64 MiB  | 8 maximum-size dumps; about 180× the workspace's estimated dumps          |
| `REGISTRY_ENTRIES`           | 65,536  | per collection; about 69× the workspace's 945 steps                       |

Limits are inclusive, apply to whole bytes of each stream, and are checked
before owned allocation (dump preflight measures each raw entry with
`RawValue`).

## Surprises & discoveries

- `cargo_metadata::Message::parse_stream` silently maps *any* deserialization
  failure (including malformed JSON inside a valid-looking JSON line) to
  `Message::TextLine`, so preserving its behaviour verbatim would accept
  malformed build messages. The plan therefore deserializes structured records
  directly while still ignoring plain non-JSON text.
- `process-wrap` 9.1.1 (already in the lockfile for `rstest-bdd-harness`'s
  `nested-cargo-process-tree` feature) declares `rust-version = 1.87.0`, so
  enabling the feature on `cargo-bdd`'s dependency does not raise any floor.
- `cargo-mutants` 27.1.0 emits struct-field deletion mutants without applying
  the `--re` filter (`visit.rs` pushes `Genre::StructField` directly instead of
  going through `collect_mutant`), so even a narrowly filtered survey over this
  branch's registry files also tests unrelated struct-field mutants in
  `rstest-bdd-macros` and `rstest-bdd-server`. Those eight mutants are ignored
  when reporting the survey; the checked snapshot separates them.
- The CLI fixture preparation (`prepare-nested-fixtures`) runs
  `cargo bdd steps`, which now bounds each nested `cargo test --no-run` at the
  harness's 300 s deadline. On a host where the shared compile-admission queue
  is 130–220 requests deep, the fixture's first cold build spends the whole
  bound queued (log `/tmp/1146-gate-test.out`, retries
  `/tmp/1146-prepare-fixtures-retry{2,3}.out`), so preparation fails before the
  suite starts. Warming the fixture with the identical cargo invocation directly
  (`cargo test --no-run --message-format=json --all-features
  --package rstest-bdd-cli-fixture --test diagnostics_fixture`
  from the fixture directory with the same target root) finished in 4 m 38 s
  and the preparation test then passed in 87 s. This is the recorded
  host-contention baseline for nested-Cargo tests, not a regression of the 300
  s bound; hosted CI has no admission pool.

## Decision log

- **D1: Kani, not Verus, for merge admission.** The admission decision uses
  bounded machine counters and mutates three real vectors; Kani exercises the
  shipped function without a copy, and avoids depending on #1147's multi-root
  Verus work. Order claims are reported within explicit sequence bounds.
- **D2: Stack on #1145's commit.** The process-path migration cannot be correct
  without #1145's per-stream completeness evidence; the pure admission work is
  developed first and the harness integration lands on top of #1145's published
  commit. (See `Risks` for the escalation trigger.) The integration was first
  stacked on `997aa20c7` (the then-published #1145 harness tip) and is now
  rebased onto `566687f3d`, the #1145 branch head that carries its own lint and
  documentation fixes; after #1145 was rebased onto `main`, the stack was
  replayed onto its new head `6dc01bb8d`.
- **D3: Metadata is bounded by the stream limit, not the entry limit.** The
  metadata JSON spans the whole stdout, so the 8 MiB stream cap bounds the
  document; the 256 KiB entry limit is enforced on individual build-message
  lines and dump entries. The previous `MetadataCommand::exec` rule (non-zero
  exit fails the lookup) is preserved explicitly before parsing.
- **D4: Aggregate limits are floored, per-invocation limits follow the 4×
  rule.** The per-stream and per-record bounds are four times the measured
  maxima rounded up to a power of two; the aggregate byte and entry budgets are
  set generously (64 MiB, 65,536 entries per collection) so a consumer
  workspace much larger than this repository is not refused, while the per
  stream and per record caps still bound any single child's memory.
- **D5: Local `INVOCATION_TIMEOUT` pending a harness re-export.** #1145's
  `CHILD_TIMEOUT` stays `pub(super)`, so `registry::INVOCATION_TIMEOUT` names
  the same 300 s bound; when #1145 exports it the constant will be replaced.
- **D6: #1115 qualification uses the unmerged PR #1162 tooling on a scratch
  merge.** The `scripts/release_*.py` gate exists only on the #1115 branch
  (`db54de171`, PR #1162), which is not yet merged to `main`; the base this
  branch stacks on predates the `cargo-platform` floor bound, so a candidate
  from this branch alone shows the same pre-existing `cargo-platform 0.3.5`
  offender as the #1145 base. The feature change is therefore qualified by
  packaging the branch with #1115's `package_train`, running its CLI case
  graph-only, and repeating on a detached scratch merge with #1115
  (`5013d7064`), where both resolver modes pass. Follow-up: re-run
  `uv run python scripts/rc_release_train.py qualify --graph-only` once #1115
  merges and this branch is rebased onto it.
- **D7: Overlapping harness lint fixes defer to #1145.** While this branch was
  stacked on the #1145 branch, it carried eight small fix-up commits for lint,
  rustdoc-link and capability-filesystem findings in #1145-owned files. #1145
  has since fixed the same files on its own branch. The rebase onto `566687f3d`
  therefore resolves every conflict in those files by taking #1145's version,
  dropping the now-empty duplicate fix-up commits. Keeping this branch's
  versions would both duplicate ownership and risk reintroducing a style #1145
  has already settled; the cargo-bdd registry change is the only subject of
  this branch.

## Conformance basis

- [Issue 1146](https://github.com/leynos/rstest-bdd/issues/1146) and its
  CodeRabbit coding plan;
  [NIH reduction tracker #1134](https://github.com/leynos/rstest-bdd/issues/1134)
  acceptance criteria (verification and compatibility).
- [Issue 1145](https://github.com/leynos/rstest-bdd/issues/1145) completeness
  contract (prerequisite);
  [#997](https://github.com/leynos/rstest-bdd/issues/997) / PR #1047 (Windows
  tree termination); [#1115](https://github.com/leynos/rstest-bdd/issues/1115)
  (packaged-floor qualification).
- Governing standards: `AGENTS.md`, `docs/developers-guide.md`,
  `docs/testing-strategy.md`, `docs/rstest-bdd-design.md` §3.13 (nested-cargo
  supervisor), ADR-0030, ADR-0037.

Trace chain:

```plaintext
I1146-AC1 (supervised process lifetime) -> M3 -> tests::fake_process_* + #1145 complete_bytes
I1146-AC2 (limits, accounting, no prefix acceptance) -> M1/M2 -> registry::admission proptest + Kani
I1146-AC3 (skip vs abort, distinguishable errors) -> M2/M3 -> cli boundary tests
I1146-AC4 (floor, feature qualification, fake processes) -> M4 -> floor + resolver-2 consumer checks
I1146-AC5 (owner, migrated callers, removed code) -> M3 -> diff inventory
I1146-VER (proptest, Kani, mutation, native) -> M1..M4 -> evidence table
```

## Verification plan

| Obligation                | Invariant                                                                                                                                                | Method                                                                                                                  | Artefact                                           | Discharge                                                                                                     |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Inv-1 (bounds)            | For every accepted dump, accounted bytes and entries never exceed their caps; arithmetic never overflows.                                                | Kani on the shipped accounting function with arbitrary `usize` counters, plus proptest.                                 | `registry::admission` unit tests + a Kani harness. | All Kani checks pass, including exact-capacity and overflow cases; a seeded off-by-one fault is rejected.     |
| Inv-2 (atomic admit)      | A refused dump leaves the accepted registry and counters unchanged; an accepted dump appends incoming entries after existing ones.                       | Kani with up to 3 dumps and 3 entries per array, symbolic limits; proptest over full decode oracle.                     | Kani harness + `proptest` merge test.              | Refusal leaves vectors equal to the pre-state; acceptance equals `old ++ incoming`; oracle comparison passes. |
| Inv-3 (no partial prefix) | Only a stream at clean EOF with zero discarded bytes authorizes parsing; a valid JSON prefix followed by extra bytes or an unfinished stream is refused. | Unit tests at the decode boundary; native tests with a fake binary that writes a valid object then stalls or overflows. | `registry::decode` tests + CLI boundary test.      | Decode returns error before `from_slice`; CLI exits non-zero with empty stdout.                               |
| Inv-4 (skip vs abort)     | Unsupported-flag skip only on non-zero exit with complete invocation and complete stderr; failed build only on complete streams; anything else aborts.   | Table tests + CLI boundary tests with fake binaries.                                                                    | `registry` unit tests + `cli` integration tests.   | Each route asserted by exit status, stdout emptiness, and stderr message category.                            |
| Inv-5 (real processes)    | Full pipes do not deadlock; descendant-held handles do not hang; malformed messages and oversized output are distinguishable.                            | Native subprocess tests under a watchdog; real Cargo on the minimal fixture.                                            | `crates/cargo-bdd/tests` + existing CLI suite.     | Tests pass; `cargo test --locked -p cargo-bdd` passes; fixture prepared per repository script.                |

Axioms: the OS delivers bytes written to a pipe to the reader in order and
reports EOF when all write ends close; `serde_json` and `cargo_metadata` decode
their documented formats; #1145's completeness predicate is the only authority
on stream completion.

### Evidence recorded so far

- **Kani (bounded) on `Admission::admit`** — two harnesses over
  `crates/cargo-bdd/src/registry/admission_kani.rs`, run with
  `--output-format terse`: `admission_sequence_matches_model` and
  `overflowing_counter_is_refused`. Both SUCCESSFUL (0 failed; 2 of 2 `cover!`
  goals satisfied in the sequence harness), run on the rebased tree at
  `a029e7feb`, after the limits change, and again after the Clippy-driven
  rewrite of `admit` into `(proposed, limit, category)` tuples (6.0 s and 1.2
  s). Bounds: ≤3 dumps, ≤2 entries per array, ≤4 bytes per dump, limits ≤12;
  `usize::MAX` limits in the overflow harness. This establishes, within those
  bounds, that a refusal leaves the accepted totals unchanged, an acceptance
  matches the model, and overflow is refused. Entry order is not claimed by
  Kani; it is covered by the proptest below.
- **proptest** — `admission_agrees_with_the_oracle` and
  `overflowing_addition_is_refused` (`registry/admission_tests.rs`);
  `aggregate_admission_matches_the_full_decode_oracle`
  (`registry/collector/aggregate_tests.rs`, drives the shipped
  `Collector::admit`, compares acceptance, aggregate totals, ordered
  concatenation and refusal atomicity with an independent `serde_json::Value`
  full-decode oracle); `preflight_agrees_with_the_full_decode_oracle`,
  `the_record_limit_is_inclusive`, and
  `trailing_byte_after_a_complete_document_is_refused`
  (`registry/decode_tests.rs`).
- **Unit/boundary tests** — the `cargo-bdd` binary suite passes with 91 tests
  (`cargo test -p cargo-bdd --bin cargo-bdd`), including the fake-Cargo suite
  (`collector/boundary_tests.rs`) covering metadata failure modes, full pipes,
  malformed and oversized build messages, cap-refused complete-looking dumps,
  unsupported-flag skip only on a complete invocation, descendant-held build
  and dump pipes, aggregate budget refusal, and timeout; plus
  `registry/limits/tests.rs` pinning the limit constants.
- **Mutation survey (`cargo-mutants`, in-place, scoped to the registry
  binary tests)** — pure modules `admission.rs`, `dump.rs`, `decode.rs`,
  `limits.rs`: 49 mutants generated; 44 caught, 2 unviable (mutants that cannot
  compile), 1 missed (`decode.rs:173 > with >=`) and 2 timeouts in the first
  pass. The miss was killed by adding
  `a_build_message_exactly_at_the_record_limit_is_accepted`, and the three
  missed/timeout mutants were re-run, all 3 caught in 4 m, giving 47 caught and
  2 unviable overall. The two earlier timeouts (`dump.rs:67 DumpError::fmt`,
  `dump.rs:121 count_checked -> Ok(0)`) were re-run and caught. Collector
  modules (`collector.rs`, `collector/build.rs`, `collector/stream.rs`): 57
  mutants generated; 11 caught, 3 missed, 43 unviable under `-D warnings`
  (`/tmp/1146-mutants-collector.out`). The three misses (`parse_metadata` `>`
  against `==` and `>=`; `DumpCost` `bytes` field deletion in
  `Collector::admit`) are killed by the two tests added in
  `collector/boundary_tests.rs` and `collector/admit_tests.rs`; a targeted rerun
  (`-F 'parse_metadata|Collector::admit'`, `/tmp/1146-mutants-targeted.out`)
  reports 4 caught and 2 unviable. The surviving `DumpCost` deletion mattered
  because `preflight` returns `bytes: 0`, so deleting the `bytes: stdout.len()`
  field charge leaves the pre-decode admission blind to wire bytes: an
  over-budget dump then reaches the typed decode, and the second admission
  still refuses it on bytes, so the aggregate totals were never wrong. The
  order test pins the observable difference (wire-budget refusal instead of
  `invalid registry dump JSON`). The experiment also confirmed that removing
  the wire-byte charge from the second admission would lose bytes and break the
  aggregate proptest oracle, so the double admission from the same pre-state
  stays as written. A follow-up survey of the functions changed for the review
  fixes (`classify_message_line`, `decode_message_line`,
  `validate_ignored_record`, `classify_build`, `complete_stderr_or_incomplete`,
  `parse_metadata`, `Collector::admit`) at `8b684b13c` produced 22 in-scope
  mutants: 20 caught, 2 unviable (parameter replacements leaving arguments
  unused under `-D warnings`), 0 missed, 0 timeouts (`/tmp/1146-mut-cr.out`,
  snapshot `/tmp/1146-mut-cr-outcomes/`). The run also listed eight
  out-of-scope struct-field mutants that `cargo-mutants` 27.1.0 emits
  regardless of `--re`.
- **Real fixture evidence (native, not bounded proof)** — the minimal fixture
  was built with the pinned nightly and its two test binaries exercised
  directly to record the measured sizes in the table above.
- **Gates** — `make check-fmt` exit 0; `make markdownlint` 0 errors;
  `make spelling` exit 0; `make nixie` all diagrams validated; `make lint` exit
  0 (Clippy with `-D warnings`, rustdoc with `--cfg docsrs -D warnings`,
  Whitaker Dylint suite, Python linters, file-length and script checks).
- **Floors** — `cargo +1.89.0 check --locked -p cargo-bdd --bins` passed with
  stable `RUSTFLAGS`, and
  `cargo +1.88.0 check --locked --offline --workspace
  --exclude cargo-bdd --lib --bins`
  passed in 8 m 17 s (`/tmp/1146-floor-188.out`). The active dependency graphs
  were audited with #1115's `too_new_active` at both floors with zero offenders.
- **#1115 feature qualification (graph only, floor 1.89)** — this branch's
  packaged candidate resolves `process-wrap 9.1.1` and `serde_json 1.0.158` on
  the active CLI graph; the only resolver-2 floor offender is the pre-existing
  `cargo-platform 0.3.5`, identical to the #1145 base candidate (so this branch
  adds no new offender). Combined with the #1115 branch, both resolver modes
  pass with zero offenders, and the active graph includes `process-wrap 9.1.1`,
  `serde_json 1.0.158`, `cargo_metadata 0.23.1` and `cargo-platform 0.3.2`.
  `process-wrap` 9.x and 10.x both declare floor 1.87, so the feature does not
  raise the CLI floor.
- **Outstanding** — the local `step_macros_compile` timeout (covered by the
  green hosted CI run `53121704181`), the #1115 re-run once #1115 lands,
  readiness, review and merge once #1145 merges.

## Outcomes & retrospective

The registry collection is migrated onto the #1145 supervised capture harness
and admits every dump against frozen per-stream, per-record and aggregate
limits. All three local mutation surveys are complete with no in-scope missed
mutants, both Kani harnesses pass, both floor checks pass, and the hosted
pull-request CI run `53121704181` is green (the Linux lane covers the
`step_macros_compile` test that timed out locally in compile admission).
Remaining: the #1115 qualification re-run after #1115 lands, retargeting and
marking the pull request ready after #1145 merges, review and merge.

Revision note (2027-01-01): recorded the targeted review-fix mutation survey
results (22 in-scope mutants, 20 caught, 2 unviable, 0 missed), the
`cargo-mutants` 27.1.0 struct-field filter behaviour, the second rebase onto
`6dc01bb8d`, and the current outstanding list. No behaviour or acceptance
criterion changed.
