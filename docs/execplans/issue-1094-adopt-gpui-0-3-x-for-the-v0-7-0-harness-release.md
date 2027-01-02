# Adopt GPUI 0.3.x for the v0.7.0 harness release

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE (implementation and rebased-head gates green; draft PR for
review and release-owner hand-off)

Branch: `issue-1094-adopt-gpui-0-3-x-for-the-v0-7-0-harness-release`

Issue: `leynos/rstest-bdd#1094`. Roadmap item: none.

## Purpose / big picture

`rstest-bdd-harness-gpui` 0.6.x requires `gpui ^0.2.2`. GPUI 0.3.0 makes
`stacksafe` optional behind its non-default `stacker` feature, so a consumer
can drop the legacy `stacksafe-macro` and `proc-macro-error2` chain. Any
consumer that also depends on `gpui-component` 1.0.0 is otherwise held on GPUI
0.2.2 by this harness alone.

After this change the workspace resolves `gpui` and `gpui-macros` at 0.3.0, the
published fixtures compile and run against crates.io GPUI 0.3.0, and a locked
staged-package consumer graph check proves that a `gpui-component` 1.0.0
consumer reaches one registry `gpui` node with no `stacker`, `stacksafe`,
`stacksafe-macro`, `proc-macro-error2`, or `proc-macro-error-attr2` package.
The GPUI harness keeps its one-iteration, zero-retry, drain-and-quit behaviour
and the generated attribute order stays `#[rstest::rstest]` then
`#[gpui::test]`.

## Constraints

- Keep the vendored `vendor/gpui` and `vendor/gpui-macros` shims for the
  workspace; align them to the GPUI 0.3.0 surface the harness uses rather than
  expanding them into a general GPUI implementation (ADR-0044).
- Use caret semver requirements. Keep `default-features = false` and
  `features = ["test-support"]` on the workspace `gpui` entry and leave
  `stacker` disabled.
- Preserve `GpuiHarness`: `run_test(1, &[], 0, …, None)`, `TestAppContext`
  built before the runner is invoked, cleanup on success and unwind, and
  `run_until_parked` → `forbid_parking` → `quit` → `run_until_parked`.
- Preserve the generated attribute order and the six behavioural suites
  unchanged: `attribute_policy_behaviour`, `harness_behaviour`,
  `harness_led_defaults`, `macro_compile`, `scenario_macros`, `stateful_window`.
- Do not edit completed ExecPlans or accepted historical records. Update live
  guides, the design mapping table, the v0.7.0 migration guide, and release
  notes only.
- Keep fetch and staging outside offline assertions. No test mutates the
  process environment; use child-only environment mappings through the existing
  bounded Python subprocess helper.
- Keep the repository's Python conventions, en-GB-oxendict spelling, 80-column
  Markdown prose, and 400-line module limits.
- Implementation proceeds under the accepted Coding Plan on
  `leynos/rstest-bdd#1094` and the user's instruction to implement it; this
  plan records that accepted direction rather than requesting approval again.

## Tolerances (exception triggers)

The comparison base is `1bf8d5eab` (`origin/main` at the start of work). Counts
are net lines by category, measured with `git diff --numstat <base>` plus new
untracked files. ExecPlan files are excluded from all counts. After the rebase
onto `c3295a4c2`, the pull request's accepted base and merge base is
`c3295a4c2`; counts quoted against that base exclude the files that changed
only on `main` between the two bases. A later `main` advance moves the merge
base but not the accepted base: the second rebase onto `63fc5c5a1` keeps the
same 51 non-ExecPlan file entries because the new target changes only files
this branch does not edit, and the third rebase onto `2165c66b0` also had 51
non-ExecPlan entries at the replay commit. Against the live merge base
`2165c66b0` at head `0042c6b9f`,
`git diff --name-status -M 2165c66b0 0042c6b9f` lists 53 non-ExecPlan entries
(10 added, 1 deleted, 40 modified, 2 renamed): the replayed 51 plus
`docs/roadmap.md` from the review-repair follow-up and
`scripts/tests/test_published_gpui_staging_mtime.py` from the staging-test
repair. The fourth rebase onto `349632d84` keeps the same 53 non-ExecPlan
entries against that merge base (10 added, 1 deleted, 40 modified, 2 renamed),
because the new target changes only files this branch already edits or does not
touch, and the fifth rebase onto `72be47912` keeps the same 53 entries for the
same reason. File counts use Git's default rename detection
(`git diff --name-status -M`), so a detected rename is one changed file.

The initial survey covers the root and shim manifests, the two published
fixtures, their lockfile tooling and workflow contracts, and the live docs that
name the shim. No prior GPUI-version-bump ExecPlan was found; the issue #953
plan and the current release tooling are the closest precedents.

- Files: escalate if more than 50 non-ExecPlan files change.
- Code: escalate if code changes exceed 500 net lines. Code covers Rust
  shims/tests and executable Python script/test logic.
- Configuration: escalate if configuration changes exceed 3,000 net lines,
  dominated by the two fixture lockfiles.
- Documentation: escalate if documentation changes exceed 700 net lines,
  excluding ExecPlan files.
- Interface: escalate if a public harness, macro, or library API outside the
  documented GPUI dependency adoption changes.

## Risks

- The real GPUI 0.3.0 build may require newer stable Rust than the declared
  1.88 baseline, or native libraries absent from a local host. Measure the
  stable floor and document any change rather than promising an unverified
  value.
- `gpui-component` 1.0.0's default `gpui-pre` feature pulls a large graph.
  Pin the fixture lock to 1.0.0, repin after `cargo generate-lockfile` because
  the resolver otherwise selects 1.2.0, assert the exact 1.0.0 baseline in the
  graph query, and keep the component feature off in the default E2E test
  command.
- The staged manifest check is currently a loose `sed`/`grep` assertion; make
  it reject path, Git overrides, `stacker`, missing `test-support`, and missing
  `default-features = false` without becoming brittle to normalized TOML
  formatting.
- The fixture rename touches many path strings and contract tests; miss one
  and a CI cache, Dependabot trigger, or lockfile exemption silently drifts.

## Progress

- [x] Renamed the branch, set the Lody session title, and linked the Lody
  session on issue #1094.
- [x] Phase 1 Task 1: bumped workspace `gpui`/`gpui-macros` to 0.3.0 and
  refreshed the workspace lock.
- [x] Phase 1 Task 2: shim alignment, ADR-0044, and this ExecPlan (compilation
  and suite validation tracked under Phase 3).
- [x] Phase 2 Task 1: renamed the compile fixture, migrated both fixtures to
  GPUI 0.3.0, refreshed both lockfiles, and updated Makefile/CI/Dependabot/
  lockfile tooling and contract tests.
- [x] Phase 2 Task 2: added the optional `gpui-component` compatibility graph
  regression to the staged E2E fixture, its pure graph checker, and the Python
  contract tests.
- [x] Phase 3 Task 1: run workspace and published gates. `make test` has
  failed twice on the pre-rebase head for environment-bound reasons rather than
  test assertions: the first run reached 3973/4045 tests with one 7200 s
  timeout in `rstest-bdd::trybuild_macros runner::step_macros_compile` (which
  passed in 15018 s when run directly), and the second run passed all seven
  preparation tests but then failed at test 2319/4045 because
  `feature_rebuild_invalidation nested_fixture_preparation` returned `NotFound`
  0.438 s after starting (`dep-info.record.json` was absent while
  `edit.record.json` and `addition.record.json` were present). The two affected
  binaries were rerun in isolation: `step_macros_compile` passed, the other 129
  tests passed, and `feature_rebuild_invalidation nested_fixture_preparation`
  passed in 1269 s and rewrote `addition.record.json`. The preparation test
  discards all three records and rewrites them itself, so the missing file is
  not produced by any edit in this branch. The branch was then rebased onto
  `origin/main` at `b70efb1a5` (`#1036` cap_std preparation, `#1047`
  process-wrap, `#1159`, `#1167` YAML linting, and `#1060` public-API docs);
  main's ADR-0042 and ADR-0043 moved the GPUI shim decision to ADR-0044, and
  both fixture lockfiles were regenerated with Cargo on the merged base
  (`gpui-component` repinned to 1.0.0 in the E2E lock). On the rebased head
  `6ae2d0b36` all gates passed: `make test` (preparation 7/7, main pass
  4185/4185 with 22 skipped, doctests, `--no-default-features` leg 1301/1301
  with 11 skipped, 9 fixture lockfiles up to date, pytest 1177 passed),
  `make check-fmt`, `make lint`, `make markdownlint`,
  `make test-workflow-contracts`, `make check-fixture-lockfiles`,
  `make check-published-gpui`, `make e2e-published-gpui`, `make publish-check`,
  and the three CI MSRV checks.
- [x] Milestone CI repair round after head `396254606`: the hosted `lint` job
  failed `make typecheck` with nine `ty 0.0.74` diagnostics in
  `scripts/tests/test_published_gpui_graph.py` because the test metadata model
  returned `dict[str, object]`; CodeScene reported complexity on
  `scripts/published_gpui_graph.py`; the hosted `published-gpui` job failed
  because `stage-published-gpui-e2e` now invokes `$(PROJECT_PYTHON)` and the
  job installed no `uv`; and both Windows `build-test` lanes failed setup of
  the staged-fixture contract tests because Make's `UV` resolved to a
  drive-qualified Windows path that `/usr/bin/sh` mangled. The repair landed in
  `1c6ced978`, `7b3c183d8`, and `aa4ed9d68`: the graph query is a typed pure
  model with focused helpers, the staged-manifest module has structured
  docstrings and file-entry rejection tests, the Makefile resolves `UV`/`UVX`
  through `shell_safe_path`, the `published-gpui` job installs the pinned
  `setup-uv` action, and both fixes have contract tests. On `aa4ed9d68` hosted
  `lint`, `published-gpui`, Linux `build-test`, all three MSRV lanes,
  `Verus proofs`, `changes`, and CodeScene passed; both Windows `build-test`
  lanes still failed.
- [x] Milestone CI repair round after head `aa4ed9d68`: the Windows
  `build-test` lanes failed because `uv run --script`, used by the
  shared-actions coverage runner, exports `UV` as the native Windows path
  `C:\hostedtoolcache\windows\uv\0.12.19\x86_64\uv.exe`, so the Makefile's
  `UV ?=` default was skipped and the recipe shell received the unmodified
  drive-qualified path; the shell-safe contract test also compared Python's
  `.EXE` suffix spelling with the MSYS shell's suffixless resolution. The
  repair landed in `9f52fa303`: it converts the resolved `UV` and `UVX` values
  with `override` after the `?=` defaults, normalizes the `.exe` suffix in the
  tool-path contract, and adds an inherited-`UV`/`UVX` regression test. Local
  checks passed: targeted pytest `5 + 14` and the Makefile/GPUI contract suite
  (`110 passed`), Ruff format and lint, Pylint 10.00, ty `0.0.74`,
  `mbake validate Makefile`, `make check-fmt`, `make markdownlint`, and
  `cs check` 10.00 on the changed test. On hosted CI for `9f52fa303`, `changes`,
  `lint`, `published-gpui`, all three MSRV lanes, `Verus proofs`,
  `CodeScene Code Health Review (main)`, and
  `build-test (linux, default features)` passed; both Windows `build-test`
  lanes failed one remaining assertion.
- [x] Milestone CI repair round after head `9f52fa303`: the Windows
  `build-test` lanes failed only
  `test_makefile_shell_safe_path_contract.py::test_uv_and_uvx_defaults_resolve_through_the_shell_safe_helper`
  because `_normalize_tool_path` routed the received POSIX-style `/c/.../uv`
  path through `pathlib.Path`, which on Windows rewrites it to `\c\...\uv`
  before comparison with the expected `.exe`-stripped path. The repair landed in
  `0396f4597`: `_normalize_tool_path` strips the case-insensitive `.exe`
  suffix from the string directly, so both spellings compare as `/c/.../uv` and
  `\c\...\uv` is never produced. Local targeted pytest, Ruff, Pylint, ty,
  `make check-fmt`, and `make markdownlint` passed, and hosted CI on
  `0396f4597` passed every job, including both Windows `build-test` lanes.
- [x] Review repair round after head `0396f4597`: the CodeRabbit pre-merge
  checks raised two warnings and one non-failing documentation gap. The repair
  adds deterministic Hypothesis property tests for the published-GPUI graph
  query in `scripts/tests/test_published_gpui_graph.py` (generated GPUI
  versions and sources, component versions around the 1.0.0 floor, generated
  intermediate chains, and a forbidden package at a generated reachable
  position) and for the Makefile `shell_safe_path` helper in
  `scripts/tests/test_makefile_shell_safe_path_contract.py` (generated
  drive-qualified paths convert, generated POSIX paths pass through). It also
  states the GPUI 0.3 declaration, `stacker` guidance, and Rust 1.100 floor in
  the users' guide's "Using the GPUI harness" section, and refreshes this plan
  for `0396f4597`.
- [x] Review repair round after head `d5f722355`: hosted CI on `d5f722355`
  passed every job, and the CodeRabbit pre-merge checks raised two warnings.
  The repair extends the developers' guide's "Vendored GPUI test shim
  (`vendor/gpui`)" section with the GPUI 0.3.0 alignment, the `vendor/gpui` and
  `vendor/gpui-macros` roles, the ADR-0044 link, the no-op
  `TestDispatcher::drain_tasks`, `TestDispatcher::forbid_parking`, and
  `TestAppContext::run_until_parked` hooks, the macro cleanup order, and the
  shim-specific `VisualTestContext::from_window` `Option` shape. It also adds
  trybuild coverage for the changed `#[gpui::test]` expansion:
  `tests/fixtures_macros/gpui_test_context_hooks.rs` is a compile-pass fixture
  applying `#[gpui::test]` to a `&mut gpui::TestAppContext` parameter and
  calling the new hooks, and
  `tests/fixtures_macros/gpui_test_generic_rejected.rs` is a compile-fail
  fixture pinning the shim's generic-function diagnostic, both registered in
  `crates/rstest-bdd-harness-gpui/tests/macro_compile.rs`.
- [x] Rebase onto `origin/main` after all-green hosted CI on `c929909d2`: the
  pull request reported conflicts because `main` had advanced to `c3295a4c2`.
  The twelve branch commits were replayed onto `c3295a4c2` with Git's built-in
  text merge and `zdiff3`, replacing the ambient Weave selection for the
  unattended replay. Three conflicts arose in the first commit and were
  resolved by keeping `main`'s `published-gpui-v3` cache generation, `0.4.1`
  Whitaker installer pin, variant-admission preparation, DocString changelog
  entry, and cache-table prose while renaming the fixture path to
  `published-gpui-api`; the remaining eleven commits replayed unchanged. The
  merge text `mdtablefix` rewrapped the developers' guide cache table. Local
  checks on the rebased candidate passed: `make test-workflow-contracts` (567
  passed, with `FORCE_COLOR` unset), `make check-fmt`,
  `make yamllint actionlint`, `make lint-python`, `make markdownlint` (0
  errors), `make check-fixture-lockfiles` (9 lockfiles up to date, staged GPUI
  requirement contract satisfied), and
  `cargo check --locked --workspace
  --exclude cargo-bdd --exclude rstest-bdd-harness-gpui --lib --bins`
  with `-D warnings`.
- [x] Phase 3 Task 2: measured and documented the stable Rust floor. Existing
  CI MSRV commands passed (`1.88.0` workspace and `1.89.0` cargo-bdd); the
  clean consumer at `1.88.0` failed resolution, `1.89.0` failed upstream E0658
  escapes, `1.99.0` failed E0658, and `1.100.0` passed. Adapter `rust-version`
  and the three MSRV lanes are updated; the three CI MSRV commands were rerun
  on the rebased head (`RC_188=0`, `RC_189=0`, `RC_1100=0`).
- [x] Phase 3 Task 3: updated the live documentation and prepared the
  publication hand-off. The migration guide, changelog, users' guide, design
  mapping table, adapter README, developer guide, and measured floor updates
  are in place, and the draft PR carries the release-owner hand-off; the
  post-release crates.io rerun remains the maintainer's step after `v0.7.0`
  indexing.
- [x] Pre-readiness assessment repair round on head `99592843e`: the ExecPlan
  assessment found one regression-coverage defect and two verification gaps,
  and the original-issue assessment repeated the Rust-floor recheck. The
  refresh target now repins `gpui-component` to 1.0.0 after
  `cargo generate-lockfile`, the graph query requires the exact 1.0.0 baseline
  instead of any 1.x, two contract tests pin the repin order and the committed
  lockfile version, the developers' guide records the baseline contract, and the
  `gpui/stacker` negative control plus the clean staged-consumer checks at
  Rust 1.100.0 and 1.99.0 are recorded under "Surprises & discoveries" and
  "Gates and evidence". The issue assessment withdrew its claim that the
  `stacker` control was a required omission; the baseline-preservation change
  responds to the ExecPlan assessment's stronger recommendation.
- [x] Milestone CI repair after head `c8bfb23fe`: hosted
      `build-test (linux, default features)` failed two pytest cases in
      `scripts/tests/test_published_gpui_staging_mtime.py` because the test's
      Cargo stand-in returned a harness manifest naming `gpui 0.2.2` without
      `default-features` or features, which the new
      `scripts/check_staged_gpui_dependency.py` step in the staging recipe
      rejects. The stand-in manifest now mirrors the workspace's registry
      `gpui` dependency instead of a literal version, so the mtime contract no
      longer breaks when the GPUI requirement moves.
- [x] Fourth rebase after `main` advanced to `349632d84` ("Pin lint job cache
      key pairing and paid job lint exclusion (#1101) (#1153)"): the 20 branch
      commits replayed cleanly through the text merge driver, `main`'s
      `docs/developers-guide.md` paragraph and lint workflow contract modules
      are present, and the rebased candidate passed `make test-workflow-contracts`
      (678 passed), `make check-fmt`, `make markdownlint` (0 errors),
      `make lint-python`, `make check-fixture-lockfiles`, and
      `make yamllint actionlint`.
- [x] Fifth rebase after `main` advanced to `72be47912` ("Run the lockfile
      refresh only for this repository's Dependabot branches (#1189)"): the 22
      branch commits replayed identically through the text merge driver
      (`range-diff` shows every commit `=`), `main`'s Dependabot branch guard
      and developers-guide wording are preserved beside the
      `published-gpui-api` rename, and the rebased candidate passed
      `make test-workflow-contracts` (677 passed), `make check-fmt`,
      `make markdownlint` (0 errors), `make lint-python`,
      `make check-fixture-lockfiles`, and `make yamllint actionlint`.

## Surprises & discoveries

- `cargo metadata` against a scratch consumer showed that a source-path
  `rstest-bdd-harness-gpui` inherits the shim path `gpui`, so a component
  consumer would see two `gpui` nodes. Only the staged package boundary tests
  the published registry declaration, matching the accepted design choice.
- The registry lockfiles' resolved graphs include crates that declare
  `rust-version = "1.89"` (`uuid`, `smol_str`, `sirocco`, `adler32furious`),
  while `gpui` itself declares no `rust-version`. This affects the clean
  consumer floor check: record the first passing stable toolchain and recheck
  one minor below before deciding whether the adapter's `rust-version` moves.
- The 0.3.0 `gpui-macros` test expansion uses absolute `::gpui::` paths and
  calls `dispatcher.drain_tasks()`; the shim macro has been aligned for the
  cleanup call while keeping its limited signature support.
- Cargo's normalized package manifest writes `version = "0.3.0"` (not
  `"^0.3.0"`), so the staged validator accepts both caret spellings while
  rejecting `=` and `~`.
- `gpui-component` resolves to 1.2.0 unless pinned; the fixture lock records
  1.0.0 via `cargo update -p gpui-component --precise 1.0.0`, while the
  manifest keeps the caret requirement `1.0.0`.
- The component metadata check requires the fixture's committed lockfile to be
  fetched first; the existing module-scoped `staged_fixture` does this online
  before the offline assertions, so the component graph test reuses it.
- A deep compile-admission queue can make each nested Cargo invocation inside
  the GPUI trybuild preparation wait for an hour or more; preparation,
  `macro_compile`, and the GPUI harness suite all pass once the queue clears
  (52/52 tests, including `attribute_policy_behaviour`, `harness_behaviour`,
  `harness_led_defaults`, `macro_compile`, `scenario_macros`, and
  `stateful_window`), and the GPUI counter example passed 13/13. The two
  workspace MSRV checks also passed when run directly: `1.88.0` with
  `--exclude cargo-bdd` and `1.89.0` for `cargo-bdd --bins`.
- The local Rocky host lacks the development packages CI installs
  (`libfontconfig1-dev`, `libwayland-dev`, `libx11-dev`, `libx11-xcb-dev`,
  `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`,
  `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxrandr-dev`). Despite that,
  the API fixture's `cargo check --locked` passed locally (2719 s) because
  `scap`, the only crate using the X11 probe, is optional and neither the
  default features nor `test-support` enable it. The clean consumer check used
  a scratch `pkg-config` shim under `/tmp/native-dev-1094`; hosted CI installs
  the real prerequisites for the E2E fixture.
- The clean consumer measurement at Rust 1.88 fails during Cargo resolution:
  `smol_str@0.3.7` and `uuid@1.30.0` each require rustc 1.89. Pinning `uuid` to
  1.23.0 still leaves `smol_str@0.3.6` requiring 1.89, while
  `gpui_shared_string 0.3.0` requires `smol_str ^0.3.6`, so no 1.88-compatible
  graph exists.
- Rust 1.89 fails compiling upstream `gpui-macros 0.3.0` with E0658 for
  `trim_prefix_suffix` and `gpui_util 0.3.0` with E0658 for `slice_as_array`. A
  minimal feature probe shows 1.88 has no `trim_prefix_suffix` (E0599), 1.89
  through 1.99 report E0658, stable 1.100.0 and `nightly-2026-12-03` compile
  it. The full clean consumer check at 1.100.0 passed in 59 m 29 s (`rc=0`), so
  the first passing stable toolchain is Rust 1.100.0 and the adapter declares
  `rust-version = "1.100"`. The 1.99.0 recheck failed as expected:
  `gpui-macros` reported E0658 for `trim_prefix_suffix` at
  `derive_inspector_reflection.rs:169` and Cargo exited 101; the feature probe
  reports the same rejection for 1.89-1.99.
- Clean staged consumer recheck on the rebased candidate (staged 0.7.0
  artefacts restaged 2027-01-02 01:34, probe `~/.cache/msrv-probe-1094` with
  its lock regenerated offline,
  `PKG_CONFIG_PATH=/tmp/native-dev-1094/pkgconfig RUSTFLAGS=""`): Rust 1.99.0
  refused on the declared `rust-version` (rc=101), and with
  `--ignore-rust-version` it failed E0658 `trim_prefix_suffix` in
  `gpui-macros 0.3.0` (rc=101); Rust 1.100.0 passed, `Finished dev profile` in
  12m 51s (`/tmp/msrv-probe-1094-1100-99592843-repair.out`,
  `/tmp/msrv-probe-1094-199-99592843-repair.out`,
  `/tmp/msrv-probe-1094-199-ignore-99592843-repair.out`).
- Clean staged consumer recheck on `31bedcbd9` (the head the whole-plan and
  original-issue assessments asked for; staged 0.7.0 artefacts restaged on the
  same candidate, probe lock regenerated offline, `RUSTFLAGS=""` and
  `PKG_CONFIG_PATH=/tmp/native-dev-1094/pkgconfig`): Rust 1.99.0 refused on the
  declared `rust-version` (rc=101,
  `rstest-bdd-harness-gpui@0.7.0 requires rustc 1.100`), and Rust 1.100.0
  passed with `Finished dev profile` in 37m 14s, compiling `gpui v0.3.0` and
  checking the staged `rstest-bdd-harness-gpui v0.7.0`
  (`/tmp/msrv-probe-1094-1100-31bedcbd9.out`,
  `/tmp/msrv-probe-1094-199-31bedcbd9.out`). The fourth and fifth rebases moved
  only `docs/execplans`, `docs/developers-guide.md`, main's own test modules,
  and the lockfile-refresh workflow guard:
  `git diff 31bedcbd9 HEAD -- crates vendor Cargo.toml Cargo.lock
  Makefile scripts tests/fixtures`
  is empty, so the staged crate sources measured here are byte-identical to
  the rebased candidate's.
- The host's `whitaker-installer` is 0.4.0, while CI pins
  `WHITAKER_INSTALLER_VERSION` at 0.2.12 through the shared install action; the
  installed suite here is under `nightly-2026-05-28` (rustc 1.98) and CI
  installs its own action-managed copy. That runtime version difference is
  orthogonal to the source change.
- The Whitaker Dylint suite runs under its own pinned `nightly-2026-05-28`
  (rustc 1.98), and `make lint-whitaker` failed with "rustc 1.98.0-nightly is
  not supported by the following packages: rstest-bdd-harness-gpui@0.7.0
  requires rustc 1.100". Whitaker's own guidance
  (`addressing-whitaker-findings`) is to pass `--ignore-rust-version` so the
  suite can lint a crate whose declared MSRV is newer while the `msrv` job
  enforces the floor. `make lint-whitaker` and
  `tests/workflow_contracts/build_standard_test.py` now pass that flag; Clippy,
  rustdoc, and the Python linters had already passed before Clippy was known to
  be green.
- The published E2E fixture's local `nightly-2026-08-07` pin predates
  `trim_prefix_suffix`'s stabilization and cannot compile GPUI 0.3.0, so the
  fixture pin moved to `nightly-2026-12-03`, matching `rust-toolchain.toml`.
- `origin/main` advanced while the branch was under validation and now carries
  ADR-0042 (public-API documentation examples) and ADR-0043 (capability-scoped
  preparation filesystem access), so the GPUI shim decision was renumbered to
  ADR-0044 and its references updated. The rebase also brought main's
  `cap_std`/`cap-fs-ext`/`rustix`/`windows-sys` dependencies into
  `rstest-bdd-harness`, which stale-dated both published-GPUI fixture
  lockfiles; both were regenerated with Cargo on the merged base and the E2E
  fixture's `gpui-component` was repinned to 1.0.0.
- The earlier `feature_rebuild_invalidation nested_fixture_preparation`
  `NotFound` failure is a pre-existing race: `input_hash` walks the `crates`
  directory while concurrent `rstest-bdd-macros` unit tests create and remove
  `tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))` directories inside it. The
  test passes when run alone and the branch does not modify those fixtures or
  the walker.
- Hosted CI on head `396254606` exposed three independent defects. The `lint`
  job's `ty 0.0.74` check rejected `object`-typed nested metadata in the graph
  tests; CodeScene flagged the graph query's complexity; and the
  `published-gpui` job failed staging because `$(PROJECT_PYTHON)` now invokes
  `uv`, which that job never installed. Both Windows `build-test` lanes
  independently failed the staged-fixture contract tests because Make resolved
  `UV` to `C:\hostedtoolcache\windows\uv\0.12.19\x86_64\uv.exe`, whose
  backslashes the MinGW recipe shell stripped into a nonexistent command.
- The local CodeRabbit review of head `396254606` raised seven findings. All
  were valid and repaired: restore the historical `gpui 0.2.2` trial sentence
  in the design document (and add a separate v0.7.0 revalidation sentence);
  point the v0.6.0 migration guide's published-variants link at the v0.6.1 tag;
  require the exact crates.io source for `gpui-component`; add structured NumPy
  docstrings to both script modules; and add file-based rejection tests for
  `validate_staged_manifest`. The working tree also fixes a spelling-gate
  rejection (`unparseable` to `unparsable`) introduced by that docstring.
- Hosted CI on head `aa4ed9d68` showed why the Windows staging failure survived
  the `UV ?=` fix. `uv run --script`, which the shared-actions coverage runner
  uses to start pytest, exports `UV` as the native Windows executable path
  `C:\hostedtoolcache\windows\uv\0.12.19\x86_64\uv.exe`; because `?=` only
  supplies a default for an unset variable, the resolver was bypassed and the
  MinGW recipe shell received the drive-qualified path. In addition, Python's
  `shutil.which` returns the PATHEXT `.EXE` spelling while the MSYS shell
  resolves `uv` without the suffix, so the default-resolution contract test
  compared two spellings of the same executable. Converting the resolved value
  with `override` after the defaults and normalizing the `.exe` suffix for
  comparison fixes both, and an inherited-`UV`/`UVX` regression test covers the
  environment route.
- Hosted CI on head `9f52fa303` showed that `pathlib.Path` on Windows rewrites
  a POSIX-style `/c/.../uv` string into `\c\...\uv`, so routing the tool-path
  contract's received value through `Path` to strip `.exe` changed its shape
  and broke the comparison against the expected path. The default-resolution
  test now strips the suffix from the string directly, leaving
  `/c/hostedtoolcache/.../uv` unchanged.
- The CodeRabbit pre-merge review of head `0396f4597` reported the ExecPlan
  stale for `0396f4597` and found the new graph query and path helper lacking
  property tests. The helpers and regexes constrain the generated inputs so the
  Make probe stays a single shell word per path, and the graph strategies build
  a deep copy of the known-good metadata so failures isolate the generated
  dimension.
- `cargo generate-lockfile` in `tests/fixtures/published-gpui-e2e` re-resolves
  the opt-in optional `gpui-component` at 1.2.0 rather than the committed
  1.0.0; the previous graph query accepted any 1.x, so a refresh could move the
  regression off its baseline silently. `update-published-gpui-e2e-lock` now
  runs `cargo update -p gpui-component --precise 1.0.0` after generating, and
  `component_graph_violations` requires exactly 1.0.0.
- The isolated `gpui/stacker` negative control (scratch manifest in
  `~/.cache/stacker-control-1094`) resolved `stacksafe 1.0.3`,
  `stacksafe-macro 1.0.3`, and `stacker 0.1.25` beside the single crates.io
  `gpui 0.3.0` node. The manifest enables `test-support` and `stacker` on
  `gpui 0.3.0` with defaults disabled. `proc-macro-error2` was absent because
  `stacksafe-macro 1.0.3` uses `syn 3`; the forbidden-package rule and the
  `stacker` feature check would both reject this graph.
- The host's `rust-cleanup` timer deleted the worktree's `target/` tree at
  2027-01-02T01:18:45+01:00 in pressure mode, explaining the missing staged
  crates and probe build directory after the overnight interval. Cargo runs go
  through the cargo lease shim and are protected while active; the staged
  crates and the checks that read them were restaged and rerun after the sweep.
- Because `rstest-bdd-harness-gpui` now declares `rust-version = "1.100"`, a
  Cargo run on 1.99.0 refuses before compiling because
  `rstest-bdd-harness-gpui@0.7.0` requires rustc 1.100. Repeating the clean
  consumer check with `--ignore-rust-version` reaches the same upstream failure
  measured before the rebase: `gpui-macros 0.3.0` fails E0658 for
  `trim_prefix_suffix` at `derive_inspector_reflection.rs:169`. The declared
  floor therefore reflects an upstream compiler requirement, not only the
  adapter's own declaration.

## Gates and evidence

All results below were produced on the rebased head
`6ae2d0b36d6ee9824da0b0eef49acee31836e255` with clean logs under `/tmp`:

- `make test`: pass, 2027-01-01 04:50–11:43 (`make-test-1094-gpui6.out`),
  `EXIT=0`. Preparation pass 7/7, including
  `rstest-bdd-harness-gpui::macro_compile` and
  `rstest-bdd-harness-tokio::macro_compile`; main nextest pass
  `4185 tests run: 4185 passed, 22 skipped`; workspace doctests passed; the
  `--no-default-features` leg `1301 tests run: 1301 passed, 11 skipped`; 9
  fixture lockfiles up to date; pytest `1177 passed`. The GPUI counter example
  ran 13 tests and the component graph test
  `test_component_consumer_graph_unifies_gpui_and_excludes_stacker` is part of
  the 9 tests in `test_published_gpui_e2e_lockfile_contract.py`. The six
  protected suites and `dependency_graph` ran and passed.
- `make check-fmt`: pass (`check-fmt-1094-rebase3.out`).
- `make lint`: pass, 2027-01-01 04:49 (`lint-1094-rebase-full.out`,
  `EXIT=0`), covering Clippy, rustdoc with docsrs flags, Whitaker with
  `--ignore-rust-version`, Pylint, and the script checks.
- `make markdownlint`: pass, 0 errors (`markdownlint-1094-rebase3.out`).
- `make test-workflow-contracts`: 566 passed (`wf-contracts-1094-final.out`).
- `make check-fixture-lockfiles`: 9 lockfiles up to date
  (`check-fixture-lockfiles-1094-final.out`).
- `make check-published-gpui`: pass (`check-published-gpui-1094-final.out`,
  `EXIT=0`, 2027-01-01 05:28) with `gpui 0.3.0` and the staged manifest
  contract check.
- `make e2e-published-gpui`: pass (`e2e-published-gpui-1094-final.out`,
  `EXIT=0`, 2027-01-01 06:28). It staged the 0.7.0 crates against crates.io
  `gpui 0.3.0`, ran the two stateful scenarios
  (`scenario_reconstructs_visual_context_from_durable_handles` and
  `scenario_opening_second_window_starts_from_reset_state`), and passed 2/2
  tests. The scenarios reconstruct `gpui::VisualTestContext` from stored
  `Entity`/`AnyWindowHandle` values, increment the entity to 1, and assert a
  fresh window for the reset-state case.
- `make publish-check`: pass (`publish-check-1094-final.out`, `EXIT=0`,
  2027-01-01 12:25). Lading dry-ran the eight-crate publish order, finding all
  11 lockfiles fresh.
- CI MSRV commands with `RUSTFLAGS='-D warnings -Clink-arg=-fuse-ld=mold'`
  (`msrv-1094-rebase-wrapper.out`): `1.88.0` workspace excluding `cargo-bdd` and
  `rstest-bdd-harness-gpui` `RC_188=0`; `1.89.0` `cargo-bdd --bins` `RC_189=0`;
  `1.100.0` `rstest-bdd-harness-gpui --lib` `RC_1100=0`.
- Lockfile inspection: workspace `Cargo.lock`, `published-gpui-api/Cargo.lock`,
  and `published-gpui-e2e/Cargo.lock` each contain one `gpui 0.3.0` and one
  `gpui-macros 0.3.0` node, no `gpui` 0.2.x, and no `stacker`, `stacksafe`, or
  `proc-macro-error2` packages.

## Decision log

- Keep the vendored shims for v0.7.0 and verify real GPUI through the
  published fixtures and a staged component consumer check (ADR-0044).
- Rename the compile fixture to `tests/fixtures/published-gpui-api` and its
  target to `update-published-gpui-api-lock`, as specified by the accepted
  plan, rather than leaving a version-specific directory name.
- Reuse the existing staged E2E fixture for the component graph check with an
  optional `component-compat` feature, so default E2E execution does not compile
  `gpui-component`.
- Tolerances: the code-category net change exceeds the 500-line code tolerance
  because it includes the new staged-manifest validator, the pure graph
  checker, and their focused Python tests (about 660 new lines, plus a small
  number of existing test-path updates). The accepted plan explicitly requires
  both validators and their regression tests, so the work continues under the
  accepted scope; if the maintainer prefers a different split, the checker and
  validator can be condensed without changing their contract.
- Files tolerance: measured against the accepted base `c3295a4c2` at
  `838cd996b`, `git diff --name-status -M c3295a4c2 838cd996b` lists 51
  non-ExecPlan files (10 added, 1 deleted, 38 modified, 2 renamed; the
  `published-gpui-0-2-2` to `published-gpui-api` lockfile move is the sole
  delete-and-add pair because the lockfile is not matched as a rename). That
  exceeds the 50-file trigger by one file, and the rebaseline replaces the
  original `1bf8d5eab` count of 287 entries, which includes files changed only
  on `main` before the rebase. The accepted plan explicitly requires the staged
  manifest validator, graph checker, their focused Python tests, the trybuild
  fixtures for the rewritten `#[gpui::test]` expansion, ADR-0044, and the
  migration guide updates, so the work continues under accepted scope; the
  trybuild fixtures and the graph regression are the new files that tip the
  count over the trigger. At head `0042c6b9f` against merge base `2165c66b0`,
  the count is 53 non-ExecPlan entries: the replayed 51 plus `docs/roadmap.md`
  from the review-repair follow-up and
  `scripts/tests/test_published_gpui_staging_mtime.py` from the staging-test
  repair, both within the accepted scope, so the exception still stands. The
  fourth rebase onto `349632d84` adds no changed files to that count: `main`
  touched `docs/developers-guide.md`, which this branch already modifies, and
  added new files that are not in the branch diff, so the count remains 53
  non-ExecPlan entries against the new merge base. The fifth rebase onto
  `72be47912` touches only files this branch already changes
  (`docs/developers-guide.md`,
  `.github/workflows/refresh-derived-fixture-lockfiles.yml`,
  `tests/workflow_contracts/derived_fixture_lockfiles_test.py`), so the count
  stays 53.
- Raise only `rstest-bdd-harness-gpui` to `rust-version = "1.100"`; keep the
  non-GPUI library baseline at 1.88 and `cargo-bdd` at 1.89, since those own
  checks still pass. The 1.88 MSRV leg excludes the GPUI adapter, and a 1.100.0
  leg checks the adapter's declared floor.
- Move the published E2E fixture's local toolchain pin from
  `nightly-2026-08-07` to `nightly-2026-12-03` (the workspace build pin), the
  first available pin whose compiler accepts GPUI 0.3.0's stable-library usage;
  the clean consumer measurement remains the separate source of the stable
  floor.
- Rebase onto `origin/main` at `b70efb1a5` before the final gate run and
  renumber the shim ADR to 0044, keeping main's ADR-0042 and ADR-0043. The
  fixture lockfiles were refreshed by Cargo after the merge rather than
  hand-resolved.
- Normalize only drive-qualified paths at Make variable definition time
  (`shell_safe_path` for `UV` and `UVX`), rather than replacing
  `$(PROJECT_PYTHON)` or invoking `python3` directly. `PROJECT_PYTHON` is
  protected by the Python-baseline contract, and keeping the helper at the
  variable boundary fixes every recipe that reaches `uv`, not only staging.
  Apply it with `override UV := $(call shell_safe_path,$(UV))` after the `?=`
  defaults, because an environment or command-line `UV` bypasses `?=`; the
  hosted coverage runner's `uv run --script` exports exactly such a value.
- Install the pinned `astral-sh/setup-uv` action in the hosted `published-gpui`
  job, matching `build-test-config-only`, rather than caching `uv` in the
  fixture cache set or relying on the runner image.
- Require the exact `gpui-component` 1.0.0 baseline in the graph query and
  repin it after `cargo generate-lockfile` in `update-published-gpui-e2e-lock`:
  the manifest keeps its caret `1.0.0` requirement, while the regression lock
  stays on the baseline the accepted plan names. This strengthens the contract
  beyond the issue's ">= 1.0.0" wording in response to the ExecPlan assessment.
- Record the `gpui/stacker` negative control as an isolated scratch measurement
  rather than adding a gated fixture: the issue's acceptance criterion requires
  only the normal consumer graph to exclude `stacker`, and a stacker fixture
  would add registry resolution outside the committed lockfile set and its
  prefetch path.

## Outcomes & retrospective

The workspace, vendored shims, harness adapter, both published fixtures,
Makefile/CI workflows, Dependabot/lockfile tooling, and live documentation now
target `gpui ^0.3.0` for the v0.7.0 release. All Phase 3 gates passed on the
rebased head `6ae2d0b36`, including `make test`, `make lint`,
`make check-published-gpui`, `make e2e-published-gpui`, `make publish-check`,
and the three CI MSRV checks. The measured stable floor is Rust 1.100.0 for a
consumer of `rstest-bdd-harness-gpui`; the non-GPUI workspace keeps 1.88 and
`cargo-bdd` keeps 1.89. Lessons: validating published behaviour requires the
staged package boundary (path dependencies bypass the registry manifest), and
the shared compile-admission queue makes full workspace gates take hours, so
per-test timeouts are sized as hang detectors and the preparation pass is kept
outside the timed suite. The pre-existing `nested_fixture_preparation`
input-hash race against concurrent unit-test temporary directories was observed
once on the old base and did not recur on the rebased head; it remains an
unrelated flake. Release publication, the post-indexing consumer rerun,
tagging, and the public API baseline remain with the maintainer per
`docs/releasing-crates.md`.

## Context and orientation

The workspace root `Cargo.toml` maps `gpui` to `vendor/gpui` and `gpui-macros`
to `vendor/gpui-macros` with version-plus-path dependencies.
`crates/rstest-bdd-harness-gpui` consumes only the GPUI test-support surface.
`tests/fixtures/published-gpui-api` is a compile-only fixture for the
documented published stateful snippets; `tests/fixtures/published-gpui-e2e` is
a staged, nightly-pinned executable fixture.
`scripts/check_gpui_mapping_table.py` keeps the users' guide and design mapping
tables aligned. The Makefile packages first-party crates into
`target/published-gpui-e2e/` and validates the staged manifest.

## Conformance basis

Upstream: `leynos/rstest-bdd#1094` body and the accepted Coding Plan comment.
Repository guidance: `AGENTS.md`, `docs/documentation-style-guide.md`,
`docs/developers-guide.md`, `docs/releasing-crates.md`, ADR-0044.

Trace links:

```plaintext
issue-1094 workspace resolution -> EP-M1 -> Cargo.lock gpui 0.3.0
issue-1094 harness compatibility -> EP-M1 -> six behavioural suites
issue-1094 published fixtures   -> EP-M2 -> check-published-gpui, e2e-published-gpui
issue-1094 component graph      -> EP-M2 -> component-compat metadata test
issue-1094 MSRV and release     -> EP-M3 -> MSRV checks, migration guide, publish-check
```

## Verification plan

- Invariant V1: the workspace lock and both fixture locks contain no `gpui`
  0.2.x node, and the workspace lock contains one path `gpui 0.3.0` and one path
  `gpui-macros 0.3.0`. Method: parse each lockfile with `cargo metadata` and
  inspect package names/versions/sources.
- Invariant V2: the staged harness manifest declares GPUI as a caret-compatible
  crates.io dependency with `test-support`, defaults disabled, no path, no Git
  source, and no `stacker` feature. Method: Makefile staging assertion plus a
  focused shell check; a mutation removing `test-support` or adding `path` must
  fail the check.
- Invariant V3: a consumer with the staged 0.7.0 harness and
  `gpui-component 1.0.0` resolves exactly one crates.io `gpui` 0.3.x node,
  enables `test-support`, and excludes the legacy `stacker`/`stacksafe`/
  `proc-macro-error2` chain. Method: offline `cargo metadata` graph walk in
  `scripts/tests/test_published_gpui_e2e_lockfile_contract.py`; failure output
  names versions, sources, and features. The query requires the exact
  `gpui-component` 1.0.0 baseline, and the contract tests pin the lockfile
  version and the refresh target's repin order. A control that enables
  `stacker` would reintroduce `stacksafe` and be rejected; the scratch control
  recorded under "Surprises & discoveries" confirmed it resolves
  `stacksafe 1.0.3` and `stacksafe-macro 1.0.3`.
- Invariant V4: the six existing GPUI suites keep their current behaviour and
  the generated attribute order remains `#[rstest::rstest]` then
  `#[gpui::test]`. Method: run those suite targets under `make test` with
  `native-gpui-tests`.
- Invariant V5: the documented Rust floor matches measured stable compiler
  checks for the workspace and a clean library consumer against staged 0.7.0
  artefacts and registry GPUI 0.3.0. Method: CI MSRV commands plus a staged
  consumer check at the measured floor and one stable minor below it.

Axioms: the crates.io GPUI 0.3.0 and `gpui-component` 1.0.0 manifests are
trusted as the external contract; the existing Cargo resolver and native
platform libraries behave as documented.

## Plan of work

### EP-M1 Workspace GPUI 0.3.0 adoption and shim alignment

Bump the workspace and shim manifests, align the shim surface used by the
harness and `#[gpui::test]`, record ADR-0044, link it from the design and
contents index, and add this ExecPlan.

Acceptance: `cargo metadata` shows path `gpui 0.3.0`; `make check-fmt`, focused
GPUI crate tests, and Clippy pass; no `stacksafe` enters the workspace lock.

### EP-M2 Published fixtures and component compatibility regression

Rename the compile fixture and its lock refresh target, migrate both fixtures to
`gpui = "0.3.0"` with `test-support`, add the staged manifest contract,
refresh both committed lockfiles, and add the optional `gpui-component =`
`"1.0.0"` `component-compat` feature to the E2E fixture with a locked offline
metadata graph test.

Acceptance: `make check-published-gpui`, `make e2e-published-gpui`,
`make check-fixture-lockfiles`, `make test-workflow-contracts`, and the new
pytest graph check pass; the new test reports one registry GPUI node and no
legacy macro chain.

### EP-M3 Validation, Rust floor, documentation, and release hand-off

Run the full documented gates, measure the stable floor, update the v0.7.0
migration guide, users' guide, design mapping table, developers' guide, and
release notes, and hand publication to the maintainer.

Acceptance: every listed gate passes; the migration guide documents the
compatible 0.7 dependencies, GPUI 0.3 with `test-support`, the component 1.0
baseline, `stacker`'s graph effect, and the measured Rust floor;
`publish-check` passes.

## Milestones and plateaus

`EP-M1` (workspace plus shim), `EP-M2` (published fixtures plus component
graph), and `EP-M3` (validation and documentation) are each safe commit
plateaus. The plan is complete only when all three pass and the PR is created
as a draft for review.

## Concrete steps

1. Bump `Cargo.toml`, `vendor/gpui/Cargo.toml`, `vendor/gpui-macros/Cargo.toml`
   and refresh `Cargo.lock`.
2. Align shim dispatcher/context hooks and macro cleanup, write ADR-0044 and
   this plan.
3. Rename the compile fixture, update Makefile/CI/Dependabot/lockfile tooling
   and contract tests, refresh both fixture locks.
4. Add the component-compat feature and pytest metadata graph check.
5. Run gates, measure MSRV, update docs, commit in coherent milestones, push,
   and open a draft PR with the Lody session link.

## Validation and acceptance

- `cargo metadata --locked --format-version 1` and all lockfiles: no `gpui`
  0.2.x, one GPUI node in the component consumer graph.
- `make check-fmt`, `make lint`, `make markdownlint`, `make test`,
  `make test-workflow-contracts`, `make check-fixture-lockfiles`,
  `make check-published-gpui`, `make e2e-published-gpui`, `make publish-check`.
- Focused suites: `attribute_policy_behaviour`, `harness_behaviour`,
  `harness_led_defaults`, `macro_compile`, `scenario_macros`, `stateful_window`,
  `dependency_graph`, the GPUI counter example, and the component metadata
  test.

## Idempotence and recovery

Lockfile refreshes use Cargo commands, not hand edits. The fixture mutation
test restores the committed lockfile in a `finally` block. Re-running staging
removes and recreates `target/published-gpui-e2e/`. If a gate fails, repair the
candidate before requesting another CodeRabbit review.

## Artefacts and notes

Logs are written under `/tmp` with the project and branch name in the filename
where practical. The PR description will reference this plan, ADR-0044, and the
Lody session.

## Revision note

2026-12-30: initial plan authored from the accepted issue #1094 Coding Plan.
2026-12-31: recorded completed Phase 2 tasks, the staged manifest and component
graph findings, the Python contract-test details, and the local native
prerequisite observation; updated Phase 3 status while the clean consumer floor
and published checks are measured. 2026-12-31: recorded the measured Rust
1.100.0 floor, the `1.88`/`1.89`/`1.100` MSRV lane split, the
`nightly-2026-12-03` E2E fixture pin, and the corrected API-fixture
native-prerequisite observation; the `1.99.0` recheck failed as expected and
final gates remain in progress.

2027-01-01: rebased the branch onto `origin/main` at `b70efb1a5`, which moved
the shim decision to ADR-0044 and added dependencies that required regenerating
both fixture lockfiles; recorded the pre-existing `nested_fixture_preparation`
input-hash race and restarted the final gates on the rebased head.

2027-01-01: recorded the completed rebased-head gate evidence (`make test`,
`make lint`, `make check-published-gpui`, `make e2e-published-gpui`,
`make publish-check`, the three MSRV checks, and pytest), marked Phase 3
complete, and wrote the outcomes and release hand-off notes.

2027-01-01: recorded the milestone CI failures on head `396254606` and the
repair pass: typed the graph-test metadata model for `ty 0.0.74`, decomposed
the graph query to clear CodeScene complexity, pinned `setup-uv` in the
`published-gpui` job, and added the shell-safe `UV`/`UVX` path resolver for
MinGW's POSIX recipe shell with contract tests. The repair landed as
`1c6ced978`, `7b3c183d8`, and `aa4ed9d68`; hosted CI on `aa4ed9d68` passed
everything except both Windows `build-test` lanes.

2027-01-01: diagnosed the remaining Windows failures on `aa4ed9d68`: the
coverage runner's `uv run --script` exports a native `UV` path that bypassed the
`?=` default, and the tool-path contract compared `.EXE` with the MSYS shell's
suffixless resolution. Applied `override UV`/`UVX` conversion after the
defaults, normalized the `.exe` suffix in the contract test, added the
inherited-value regression test, and refreshed the developer guide.

2027-01-01: recorded hosted CI on `9f52fa303`, where every job except both
Windows `build-test` lanes passed and the remaining failure was `pathlib.Path`
rewriting the POSIX-style `/c/...` tool path into backslashes; changed the
contract's suffix normalization to string slicing and refreshed the plan.

2027-01-01: recorded all-green hosted CI on `0396f4597`, where both Windows
`build-test` lanes passed, and recorded the CodeRabbit review round: added
Hypothesis property tests for the graph query and the `shell_safe_path` helper,
stated the GPUI 0.3 declaration and Rust 1.100 floor in the users' guide's
"Using the GPUI harness" section, and refreshed the plan.

2027-01-01: recorded all-green hosted CI on `d5f722355` and the next CodeRabbit
review round: extended the developers' guide's vendored GPUI shim section with
the 0.3.0 alignment, shim hooks, macro cleanup order, and `from_window` shape
differences, added compile-pass and compile-fail trybuild fixtures for the
changed `#[gpui::test]` expansion, and refreshed this plan.

2027-01-02: recorded all-green hosted CI on `c929909d2` and the rebase onto
`origin/main` at `c3295a4c2` after the pull request became conflicted. Three
conflicts in the first replayed commit (`ci.yml`, `CHANGELOG.md`,
`developers-guide.md`) were resolved by combining `main`'s cache generation,
installer pin, variant-admission preparation, changelog entry, and cache-table
prose with the `published-gpui-api` rename, and the remaining commits replayed
unchanged; the rebased candidate passed the local Markdown, YAML, Python,
lockfile, and workspace check gates.

2027-01-02: recorded the pre-readiness assessment repair round on `99592843e`.
The `update-published-gpui-e2e-lock` target now repins `gpui-component` to the
1.0.0 baseline after `cargo generate-lockfile`, the graph query requires that
exact baseline, two contract tests pin the repin and the committed lockfile
version, and the developers' guide describes the baseline contract. The
`gpui/stacker` negative control and the clean staged-consumer recheck at Rust
1.100.0 (pass), 1.99.0 (declared `rust-version` refusal), and 1.99.0 with
`--ignore-rust-version` (E0658 `trim_prefix_suffix` in `gpui-macros 0.3.0`) are
recorded in this plan. The ExecPlan assessment follow-up on `838cd996b` found
no confirmed implementation defect and raised one plan-governance exception:
the file tolerance's comparison base and rename treatment. The Tolerances
section and Decision log now rebaseline the file count on the accepted base
`c3295a4c2` with Git's default rename detection (51 non-ExecPlan files against
the 50-file trigger, including the `published-gpui-api` lockfile delete-and-add
pair), and the hosted CI result on `838cd996b` was all green.

2027-01-02: recorded the second rebase onto `origin/main` at `63fc5c5a1` ("Warm
the nested fixture builds for GitHub's runners too (#1185)"), which advanced
the target while the pull request was pending. The 14 branch commits replayed
unchanged through the text merge driver (`range-diff` shows every commit
identical), `main`'s `sccache_generation` cache-key change in `ci.yml` and its
cache-table prose in `developers-guide.md` are preserved, and the rebased
candidate passed `make check-fmt`, `make test-workflow-contracts` (567 passed),
`make yamllint actionlint`, `make markdownlint` (0 errors), `make lint-python`,
and `make check-fixture-lockfiles` (9 lockfiles up to date). The ExecPlan
file-tolerance figures still hold against the new merge base.

2027-01-02: recorded the formal review round on ready head `2dde39e64` and the
third rebase onto `origin/main` at `2165c66b0` ("Bound feature reads and retain
one source snapshot for parsing, indexing and spans (#1138) (#1173)"). The 15
branch commits replayed through the text merge driver with two conflicts in the
first commit (`docs/CHANGELOG.md`, `docs/developers-guide.md`), resolved by
keeping `main`'s new CHANGELOG entry and the `tar -xzmf` extraction guard while
carrying the GPUI 0.3 entries and the staged-manifest check paragraph;
`mdtablefix` reflowed the developers-guide paragraph. The review repairs then
landed as `829c31fe2`: non-string version rejection with array and table tests
in `scripts/check_staged_gpui_dependency.py`, `MAKEFLAGS`/`MAKEOVERRIDES`
clearing in the path-contract probe environment, the migration-checklist Rust
1.88 wording, the v0.6.1 GPUI 0.2.2 variants link, the roadmap 10.2.8 follow-up
recording `published-gpui-api` and GPUI 0.3.0, and fenced examples on the new
no-op shim methods. Local `make check-fmt`, `make markdownlint` (0 errors),
`make lint-python`, targeted pytest (30 passed),
`scripts/check_users_guide_links.py`, and `scripts/check_doc_examples.py`
passed. The third rebase keeps the same 51 non-ExecPlan file entries against
the new target.

2027-01-02: recorded the hosted CI failure on `c8bfb23fe` and its repair
`0042c6b9f`. The Linux `build-test` job failed two pytest cases in
`scripts/tests/test_published_gpui_staging_mtime.py` because the test's Cargo
stand-in returned a handwritten `gpui 0.2.2` harness manifest that the new
staged-manifest check rejects; the stand-in now derives the
`[dependencies.gpui]` table from the workspace manifest. Hosted CI on
`0042c6b9f` passed every required and expected check, and the local CodeScene
delta was clean. The non-ExecPlan file count against merge base `2165c66b0` is
now 53 (10 added, 1 deleted, 40 modified, 2 renamed), recorded in Tolerances
and the Decision log.

2027-01-02: recorded the fourth rebase onto `origin/main` at `349632d84` ("Pin
lint job cache key pairing and paid job lint exclusion (#1101) (#1153)"), which
advanced the target at 16:41Z after the CI on `31bedcbd9` passed. The 20 branch
commits replayed through the text merge driver with no conflicts; `range-diff`
shows 19 commits identical and the first differing only in the
`docs/developers-guide.md` hunk context because `main` inserted a paragraph at
that anchor, while the branch's `published-gpui-api` changes are unchanged.
`main`'s new paragraph is preserved in the rebased tree. The rebased candidate
passed `make test-workflow-contracts` (678 passed, including `main`'s new lint
contract tests), `make check-fmt` (285 files formatted, 216 Markdown files
unchanged), `make markdownlint` (0 errors), `make lint-python`,
`make check-fixture-lockfiles` (9 lockfiles up to date), and
`make yamllint actionlint`. The non-ExecPlan file count against merge base
`349632d84` is 53 (10 added, 1 deleted, 40 modified, 2 renamed), unchanged from
the third rebase.

2027-01-02: recorded the completed clean staged-consumer check on `31bedcbd9`
that the whole-plan and original-issue assessments requested. With the staged
0.7.0 artefacts restaged on that candidate, the offline probe at Rust 1.99.0
refused on the declared `rust-version` (rc=101) and Rust 1.100.0 passed with
`Finished dev profile` in 37m 14s, compiling `gpui v0.3.0` and checking the
staged `rstest-bdd-harness-gpui v0.7.0`. The fourth rebase onto `349632d84`
changed no file under `crates`, `vendor`, `Cargo.toml`, `Cargo.lock`,
`Makefile`, `scripts`, or `tests/fixtures`, so the measured crate sources are
identical to the rebased candidate's. The result is recorded under "Surprises &
discoveries"; the release hand-off remains the maintainer's step.

2027-01-02: recorded the fifth rebase onto `origin/main` at `72be47912` ("Run
the lockfile refresh only for this repository's Dependabot branches (#1189)"),
which advanced the target at 17:55Z after hosted CI on `ae4fb8fba` passed every
required and expected check. The 22 branch commits replayed through the text
merge driver with no conflicts and `range-diff` shows every commit identical;
`main`'s Dependabot branch guard in
`.github/workflows/refresh-derived-fixture-lockfiles.yml`, its developers-guide
wording, and its removal of the obsolete write-permission test are preserved
beside the branch's `published-gpui-api` rename. The rebased candidate passed
`make test-workflow-contracts` (677 passed), `make check-fmt` (285 files
formatted, 216 Markdown files unchanged), `make markdownlint` (0 errors),
`make lint-python`, `make check-fixture-lockfiles` (9 lockfiles up to date), and
`make yamllint actionlint`. The non-ExecPlan file count against merge base
`72be47912` is 53 (10 added, 1 deleted, 40 modified, 2 renamed), unchanged.
