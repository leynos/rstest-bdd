# Adopt GPUI 0.3.x for the v0.7.0 harness release

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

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
untracked files. ExecPlan files are excluded from all counts.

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
  Pin the fixture lock to 1.0.0 and keep the component feature off in the
  default E2E test command.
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
- [ ] Phase 3 Task 1: run workspace and published gates.
- [ ] Phase 3 Task 2: measure and document the stable Rust floor.
- [ ] Phase 3 Task 3: update migration/guide/design/release documentation and
  prepare publication hand-off.

## Surprises & discoveries

- `cargo metadata` against a scratch consumer showed that a source-path
  `rstest-bdd-harness-gpui` inherits the shim path `gpui`, so a component
  consumer would see two `gpui` nodes. Only the staged package boundary tests
  the published registry declaration, matching the accepted design choice.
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

## Decision log

- Keep the vendored shims for v0.7.0 and verify real GPUI through the
  published fixtures and a staged component consumer check (ADR-0044).
- Rename the compile fixture to `tests/fixtures/published-gpui-api` and its
  target to `update-published-gpui-api-lock`, as specified by the accepted
  plan, rather than leaving a version-specific directory name.
- Reuse the existing staged E2E fixture for the component graph check with an
  optional `component-compat` feature, so default E2E execution does not compile
  `gpui-component`.

## Outcomes & retrospective

Implementation is in progress; workspace, fixture, tooling, graph, and
documentation changes are in place. Gate results and the measured Rust floor
are recorded in the PR once Phase 3 completes.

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
  names versions, sources, and features. A control that enables `stacker` would
  reintroduce `stacksafe` and be rejected.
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
2026-12-31: recorded completed Phase 2 tasks, the staged manifest and
component graph findings, and the Python contract-test details.
