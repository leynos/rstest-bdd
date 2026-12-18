# Warm the Linux fixture compiler cache on main pushes

This ExecPlan is a living document. The sections `Progress`,
`Surprises & discoveries`, `Decision log`, and `Outcomes & retrospective` must
be kept up to date as work proceeds.

## Purpose

A first Linux pull-request run that changes no crate source currently rebuilds
the nested fixture dependency graphs before the compiler cache has entries for
them. The goal is for the main-branch coverage warm-up job, which already
builds the outer instrumented tests without running them, to populate sccache
for the seven named fixture preparation families plus the no-default lane and
doctest dependency graph. After one main push writes those entries, a fresh
pull request that changes no crate source should hit sccache for the fixture
compiles almost as often as an unchanged rerun.

The observable outcome is a first pull-request Linux run whose sccache hit
delta and executed-compile delta are within two percentage points of an
unchanged rerun, with the fixture misses attributed and eliminated or
explicitly explained. The extra time added to the main warm-up job must be
measured and must be smaller than the time the pull request saves.

## Context and orientation

The repository is a Rust workspace at version 0.7.0 on the nightly toolchain
pinned by `rust-toolchain.toml`. `.cargo/config.toml` sets
`CARGO_NET_OFFLINE=true` for Cargo children, opts out of incremental builds and
debuginfo for the development profile, and sets the parallel frontend and
`mold` linker flags. `.github/workflows/coverage-main.yml` defines
`coverage-warmup`, which runs on Ubicloud Linux, configures sccache, restores
the registry and sccache, compiles the outer instrumented tests with
`generate-coverage@b7195f5` in build-only mode, reports statistics, and saves
the local sccache directory only on pushes to `refs/heads/main`. The
pull-request coverage lane lives in `.github/workflows/ci.yml` and runs
`make prefetch-fixture-deps` before its Linux coverage and no-default-features
steps.

The nested fixture preparation code is Rust test support. Its recipes are the
source of truth for paths, environment filtering, feature forwarding and
command arguments. A Python driver must reproduce the cache-relevant shape
without running tests, fixture binaries, doctests or trybuild diagnostics, and
without writing preparation stamps.

Evidence read for phase 1 lives outside the repository at
`/home/leynos/Projects/rstest-bdd.scratch/evidence/fixture-misses-1107/`
(`SUPPLEMENT.md`, `HANDOVER.md` and `survey-report-rstest-bdd.md`). The
authoritative cold Linux pull-request log in that directory records a first run
with 5375 compile requests, 3627 executed compiles, 901 hits, 2726 misses and
1702 non-cacheable requests. The non-cacheable breakdown is dominated by crate
types (`crate-type`: 1187) and `-o` outputs (174), which are test binaries and
linker invocations rather than cacheable library compilations.

## Constraints

- The warm-up driver is repository-owned, has an explicit allowlist of recipes
  established from observed cache counts, and never discovers recipes
  dynamically.
- The driver never executes a fixture binary, a test binary, a doctest or a
  trybuild diagnostic comparison. Trybuild generated projects compile an inert
  binary only.
- The driver never writes preparation stamps (`.stamp`) or otherwise bypasses
  the runtime stamp protocol.
- The `coverage-warmup` job uses the same sccache wrapper, backend, environment
  pins and publication guards as before. No public API and no target-tree cache
  archive is added.
- Instrumented recipes derive their test-process environment from the installed
  `cargo llvm-cov show-env`, remove the show-env leak variables, and match the
  nested child environment: target layout, encoded flags, profile destination,
  toolchain, linker, feature set and job limits.
- Recipes run serially on the two-vCPU runner. Child processes have bounded
  wall-clock time and bounded captured output, and run in their own process
  group so a timeout terminates the whole tree.
- Structure arguments are passed as an argv sequence, never through a shell.
  No secret, credential, raw environment dump or raw payload appears in logs or
  errors.
- Validation is sequential: formatting, lint, type check, tests and Markdown
  gates for the candidate worktree are not externally parallelized.

## Tolerances (exception triggers)

- Stop and report if adding the warm-up makes the `coverage-warmup` job
  approach its 240-minute timeout, or if measured cold recipe time exceeds the
  job's remaining budget after the outer compile.
- Stop and report if any recipe cannot be prepared from checked-in manifests
  and command definitions without inventing a fixture-specific manifest that
  lacks parity with a real trybuild input.
- Stop and report if the first-run versus rerun hit-rate gap cannot be brought
  within two percentage points after correcting environment or flag parity.
- Any scope expansion beyond the eight recipe families named below is an
  escalation trigger, not an autonomous decision.

## Risks

- Trybuild's generated manifest changes between versions. Mitigation: derive
  the manifest from the pinned `trybuild` crate rules and add parity tests
  against each real source manifest and feature selection.
- Sccache hashes `CARGO_*` environment variables and lexical target paths. A
  one-character difference in `CARGO_TARGET_DIR`, flags or forwarded features
  produces misses. Mitigation: centralize environment synthesis and assert the
  computed environment and argv in tests.
- A warm-up that runs tests or writes stamps could mask a fixture regression.
  Mitigation: commands use `--no-run`, `check`, `clippy` or direct trybuild
  compilation only; tests assert no test execution and no stamp creation.
- The main job's extra time could exceed the pull-request saving if a recipe
  has no cache benefit. Mitigation: report per-recipe statistics deltas and
  timing, and remove or qualify recipes with no measured benefit.

## Progress

- [x] (2026-12-18) Read evidence, survey report and handover; attributed the
  first-run misses to the named nested preparation families and the no-default
  and doctest graph shapes.
- [x] (2026-12-18) Reconciled the observed cache counts, target layouts,
  environment filtering, trybuild staging rules and command shapes for every
  allowlisted recipe.
- [x] (2026-12-18) Implement the warm-up driver modules and CLI under
  `scripts/warm_fixture_*.py`.
- [x] (2026-12-18) Add the `warm-fixture-cache` Make target, the prefetch step
  and the guarded warm-up step in `coverage-warmup`.
- [x] (2026-12-18) Add driver contract tests and workflow contract tests.
  Targeted runs pass: 80 new Python tests and 530 workflow contract tests.
- [x] (2026-12-18) Document the toolchain, backend, flags, feature forwarding,
  deliberate command differences and measurement procedure in
  `docs/developers-guide.md`.
- [x] (2026-12-18) Deterministic gates pass: `make check-fmt`,
  `make markdownlint`, `make lint`, `make test-workflow-contracts` (530 passed)
  and `make test` (preparation 7, main nextest 3453 passed, no-default nextest
  1184 passed, pytest 800 passed).
- [x] (2026-12-18) Addressed all ten CodeRabbit round-one findings: scoped
  `unittest.mock` patches, `pathlib` absolute-path check, public NumPy
  docstrings, keyword request construction, public manifest helpers, preserved
  cleanup diagnostics, Tokio profile redirection and lockfile refresh, sccache
  key generation bump to `v3`, and `CommandNotFound` handling. Re-ran
  `make check-fmt`, `make markdownlint`, `make lint`,
  `make test-workflow-contracts` (530 passed) and the Python suite (802
  passed). A full `make test` retry hit the nested-Cargo 1500 s bound under
  heavy host compile-admission saturation; it will be repeated before delivery.
- [x] (2026-12-18) Addressed the CodeRabbit round-two finding by rendering
  `WarmupError` notes in `__str__`, so a cleanup failure stays visible in the
  CLI diagnostic without replacing the command failure. Added a regression
  assertion for the rendered note text.
- [ ] Clear CodeRabbit review.
- [ ] Publish and merge the draft pull request; verify the main rollout and
  first pull-request measurement.

## Phase 1 attribution and reconciliation

The cold Linux pull-request log is dominated by nested Cargo work whose
dependency rlibs are cacheable but absent from sccache. The seven named
preparation families and their observed cold and warm counts are:

- trybuild macros (`rstest-bdd`): 601/722 requests cold versus 204 warm.
- GPUI trybuild: 574/631 requests cold versus 159 warm.
- server workspace discovery trybuild: 354/403 requests cold versus 64 warm.
- Tokio trybuild: 263/327 requests cold versus 108 warm.
- cargo-bdd CLI fixtures: 156/202 requests cold versus 73 warm.
- feature rebuild and feature addition fixtures, prelude fixtures and UI
  clippy preparation.
- doctest dependency graph: about 1.1 minutes warm versus 3.5 minutes cold.
- no-default-features graph: 2.0-2.5 minutes warm versus 4.2-5.0 minutes cold.

The outer instrumented build contributes its own misses on a cold scope, and
the remaining non-cacheable requests are linker and test-binary actions. The
later publish dry-run misses in the log occur outside the coverage step. The
allowlist therefore covers: the outer no-default-features test graph, the
doctest dependency graph, and the nested fixture preparations in both the
instrumented and no-default shapes. `variant_admission` creates a unique
temporary fixture each run and remains an explained residual miss. The residual
categories are recorded in the `Decision log`.

## Plan of work

### Milestone 1: driver

Implement Python modules under `scripts/`:

- `warm_fixture_environment.py` parses `cargo llvm-cov show-env`, rebuilds the
  instrumented test environment, and reproduces the Rust `nested_cargo`
  filtering, target resolution and profile redirection rules.
- `warm_fixture_manifest.py` models trybuild's generated dependency project for
  each source manifest, including path deps, workspace deps, feature
  forwarding, the inert bin and the exact `main.rs` bytes.
- `warm_fixture_staging.py` copies fixture trees and feature files, extracts
  the documented build script, and stages trybuild support files without
  writing stamps.
- `warm_fixture_recipes.py` builds the explicit recipe allowlist with
  structured argv, cwd and environment for both lanes.
- `warm_fixture_stats.py` parses `sccache --show-stats --stats-format=json`
  and computes deltas.
- `warm_fixture_execution.py` runs bounded child processes in their own
  process group, kills the group on timeout, and reports per-recipe name,
  elapsed time and JSON statistics delta.
- `warm_fixture_cache.py` is the Cyclopts command-line entry point.

Acceptance: pure unit tests assert environment parity, manifest parity, staging
contents, recipe commands and failure naming; command tests with `cmd-mox`
prove mocked invocations, timeout cleanup and nonzero exit handling; no test or
stamp is invoked by any recipe command.

### Milestone 2: wiring

Add a `warm-fixture-cache` Make target. In `coverage-warmup`, add the existing
locked dependency prefetch step after sccache configuration and before the
outer compile. Add a guarded warm-up step after the outer compile and before
statistics reporting and cache saving. The guard admits only pushes to
`refs/heads/main` on Linux.

Acceptance: workflow contract tests prove the prefetch precedes the warm-up,
the warm-up follows the outer compile, both precede reporting and saving, the
step never runs in pull-request or Windows contexts, and existing cache writer,
offline, lockfile and publisher contracts remain green.

### Milestone 3: documentation and rollout

Document the effective toolchain, sccache backend and wrapper, flag and feature
forwarding, deliberate command differences and the measurement procedure in
`docs/developers-guide.md`. After merge, verify the main push wrote entries in
the default-branch scope, open a fresh pull request from the warmed revision
with a non-crate change, measure the first run and an unchanged rerun, and
publish counts and timings on issue #1107. If the gap exceeds two percentage
points, correct environment or flag mismatches or remove recipes with no
measured benefit.

## Concrete recipe list

The allowlist is serial and ordered so shared target directories are staged
before dependants:

1. `doctest-dependencies`: ambient environment, workspace root; build the
   workspace libraries as test-profile libraries and the four example package
   libraries. This compiles the doctest dependency graph without running a
   doctest.
2. `no-default-features-tests`: ambient environment; compile the
   `rstest-bdd` package with `--all-targets --no-default-features` and
   `--no-run`.
3. No-default nested recipes in `target/tests`: prelude fixtures, feature
   rebuild invalidation, feature addition, trybuild `rstest-bdd` build and
   check modes with `test-support`, and UI clippy preparation.
4. Instrumented nested recipes derived from `show-env`: prelude fixtures,
   feature rebuild invalidation, feature addition, cargo-bdd CLI fixture
   targets, trybuild `rstest-bdd` build and check modes with all generated
   features, UI clippy preparation, GPUI trybuild build and check modes, Tokio
   trybuild build and check modes, the Tokio generated positive test-mode
   check, and server workspace discovery build and check modes.

Each trybuild recipe stages the generated dependency project from the pinned
rules, copies the workspace lockfile and the real support files, and compiles
only the inert `*-tests` bin. It does not add the fixture bins and does not
compare diagnostics. The Tokio test-mode recipe writes the exact positive
generated source, runs
`cargo check --offline --locked --test generated_harness_blocks`, and removes
that source afterwards. It does not compile the negative source or compare its
diagnostics.

## Deliberate differences from timed test commands

- The driver compiles dependency graphs only; it never runs a test binary,
  fixture binary, doctest or trybuild test API.
- Trybuild recipes compile the inert bin rather than every fixture bin; the
  dependency graph and cache entries are the target, and fixture bin builds are
  non-cacheable at the final link.
- Doctests cannot be compiled with `cargo test --doc --no-run` on this Cargo.
  The driver builds the workspace test-profile libraries and the example
  package libraries instead. This adds a small number of feature-variant
  dependency units and harness bins beyond the doctest units; they are recorded
  as deliberate differences.
- The feature addition preflight runs `cargo metadata` before compiling, as
  the runtime preparation does; metadata itself writes no sccache entry.
- The driver does not run the runtime's graph-cache queries, negative trybuild
  probes or variant admission; those produce either no cacheable entries or
  unique temporary inputs.

## Surprises & discoveries

- The Python driver was initially missing `cwd` on the Plumbum child spawn;
  the contract test that runs a Python child in a nested directory caught this
  before any gate ran. `run_command` now passes the command directory
  explicitly.
- Trybuild joins dependency paths lexically with `base.join(path)`, preserving
  internal `..` segments and adding a trailing slash; it does not normalize the
  path. The synthetic manifest test asserts that exact spelling so path rules
  cannot silently normalize away a cache-key input.
- The pinned Ruff (0.16.4) and the installed Ruff (0.17.6) enforce different
  preview rules, and the DF12 Pylint pass requires a diagnostic message on
  every assertion and prefers match-based type dispatch. The production modules
  and tests satisfy both pinned and current toolchains.
- Python 3.14 defers annotation evaluation, so imports used only by annotations
  can live under `TYPE_CHECKING`; the pinned ty 0.0.74 accepts this layout for
  every new module.
- The generated trybuild manifest for Tokio has no `[features]` table because
  its source manifest declares no features; its recipe still forwards the empty
  feature selection explicitly.
- The first trybuild recipe draft matched `build_test` and passed
  `--message-format=json` plus `--diagnostic-width=140`. sccache 0.12.0 (the
  version pinned by `SCCACHE_VERSION`) hashes `--error-format` and `--json`
  (only `--diagnostic-width`, `--extern`, `-L`, `--check-cfg`, `--out-dir` and
  `--color` are filtered), while trybuild's `build_dependencies` invokes plain
  Cargo without JSON output. Those recipe keys could not hit the dependency
  graph that dominates a cold pull request. The recipes now match
  `build_dependencies`, and the helper no longer accepts per-test extra flags.
- Trybuild copies the workspace `Cargo.lock` into the generated project and
  lets the probe's un-locked `cargo build` refresh it. A fresh warm-up staging
  for the Tokio generated check has no such build, so its locked check failed
  until the recipe ran `cargo metadata --offline --format-version 1` first.
  Probing a freshly staged project confirmed that metadata adds the generated
  package record and a locked metadata run then succeeds.

## Decision log

- Treat the outer instrumented build as existing coverage writer behaviour,
  not as a recipe. The new driver warms only the graphs outside that build.
- Use two build-only commands for doctest dependency warming because
  `cargo test --doc --no-run` is rejected by Cargo. The commands reuse the
  ordinary workspace manifest and existing examples, with no new manifest.
- Model trybuild staging in Python rather than invoking the trybuild crate,
  because the requirement forbids invoking trybuild's test API and comparing
  diagnostics.
- Keep the no-default lane recipes in the same allowlist and run them in
  `coverage-warmup`, because the first Linux run executes both the coverage
  step and the no-default-features step.
- Treat `variant_admission` and publish dry-run misses as explained residuals
  rather than recipes: the first creates unique temporary inputs, and the
  second runs in a separate later non-coverage step.
- Keep nested child-scratch coverage profiles under
  `target/tests/warm-fixture-cache/profiles` with the Rust helper's
  `nested-<seq>-%p.profraw` name. Sccache does not hash `LLVM_PROFILE_FILE`,
  and the target-local directory is disposable with the outer build output;
  this preserves the child-only destination while avoiding scratch files
  outside the checkout.
- Split the recipe contract tests across `test_warm_fixture_recipes.py` (shared
  allowlist helpers, ambient, nested and cargo-bdd recipes) and
  `test_warm_fixture_trybuild_recipes.py` (trybuild, UI clippy, Tokio and
  target triple contracts) so both modules remain inside the 400-line limit
  after assertion diagnostics were added.
- Match trybuild's `build_dependencies` Cargo argv rather than its per-test
  `build_test` argv. The dependency build carries the cacheable graph and has
  no JSON error format, so including `--message-format=json` would produce a
  different sccache key for every dependency unit.
- Keep the home-derived `CARGO_HOME` in the modelled test environments. A
  shell environment dump does not show it because Cargo injects it when it
  launches the test process; probing `cargo test`, `cargo nextest` and
  `cargo llvm-cov nextest` with `CARGO_HOME` unset showed `$HOME/.cargo` in all
  three, while the direct `cargo-nextest` binary omits it. CI launches nextest
  through Cargo, and sccache hashes `CARGO_HOME`, so the model must carry it.
  The cargo-bdd CLI child additionally receives an explicit home because its
  own test harness constructs that environment.
- Redirect the Tokio generated-check profiles into the scratch profile
  directory like the sibling nested recipes. Sccache does not hash
  `LLVM_PROFILE_FILE`, so the redirection does not alter the warmed key.
- Bump the sccache key generation from `v2` to `v3` across `ci.yml` and
  `coverage-main.yml`. The exact key hashes `Cargo.lock` and the toolchain, so
  without the bump a main push would restore the existing archive, skip the
  save on an exact hit, and discard the newly warmed fixture entries.
- Render `WarmupError` notes from `__str__` rather than relying on Python's
  default traceback note display. The CLI prints `str(error)`, so without this
  a cleanup failure noted during unwinding would still be hidden from the
  operator while the command failure remains the raised error.

## Verification plan

| Obligation                                                                          | Method                                                                      | Evidence and discharge                                                                                                       |
| ----------------------------------------------------------------------------------- | --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Allowlisted recipes have the observed manifest, mode, features and cwd              | Named and parameterized pytest contract tests over the recipe builder       | Every allowlisted recipe is asserted; a mutation of a feature list or target path fails its case.                            |
| Trybuild generated manifests match the real trybuild rules for each source manifest | Golden parity tests against each source manifest and pinned rule fixtures   | A missing self dep, path trailing slash, workspace dep or forwarded feature fails a case.                                    |
| Instrumented environment matches show-env and nested filtering                      | Unit tests with captured show-env output and Rust `nested_cargo` rule table | Leak variables, `CARGO_PKG_*`, `CARGO_LLVM_COV*`, target layout and profile destinations are asserted.                       |
| No recipe runs tests, fixture binaries, doctests or writes stamps                   | Command-shape and staging tests with a temporary tree                       | Commands are checked for `--no-run`, `check` or `clippy`; staging leaves no `.stamp`; Tokio source is removed after cleanup. |
| Child failure names the command; timeout kills the process group                    | `cmd-mox` and real POSIX process-group tests                                | Nonzero mock exits include argv in the error; a sleeping child and descendant are terminated at timeout.                     |
| Workflow order, guards and cache ownership remain intact                            | Existing and new workflow contract tests                                    | Prefetch precedes compile and warm-up; warm-up is main-push Linux only; report and save follow; no PR or Windows execution.  |
| Main warm-up extra time is smaller than pull-request saving                         | Post-rollout measurement on main and a fresh pull request                   | First-run and rerun sccache deltas within two percentage points; per-recipe timings and job timing published on #1107.       |

The verification is non-vacuous where a test can fail: each environment and
manifest test includes a negative control that changes one required field and
expects rejection; the timeout test observes a child that would otherwise sleep
past the bound; the workflow tests evaluate the guard against PR, Windows and
main-push contexts.

## Outcomes & retrospective

The driver, Make target, workflow wiring, direct contract tests and developers'
guide documentation are implemented and pass every deterministic local gate.
The remaining work is CodeRabbit review, draft pull request delivery and the
post-merge main rollout plus first pull-request measurement.
