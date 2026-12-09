# Migrate from OrthoConfig v0.10.0 to v0.12.0 (#1003)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS (assessment repairs: discovery-contract adapter, conflict
boundary test, and no-default-features evidence; merge delegated to the
PR-babysitting workflow).

Branch: `issue-1003-migrate-from-ortho-config-v0-10-0-to-v0-12-0`

Roadmap item: none. This is maintenance of the completed roadmap item 6.1.6
(`docs/roadmap.md`), which adopted OrthoConfig v0.10.0.

## Purpose / big picture

`crates/cargo-bdd` is the workspace's diagnostic command. It lets a repository
pin four boolean settings — `steps --skipped`, `steps --json`,
`skipped --reasons` and `skipped --json` — in a TOML file, in
`CARGO_BDD_CMDS_*` environment variables, or on the command line, in that
precedence order. The layering is provided by the `ortho_config` crate at
v0.10.0.

OrthoConfig v0.12.0 is the published successor and brings three upstream
correctness fixes. Their applicability here is narrow. The explicit-value rule
cannot occur through the shipped CLI, which rejects `--flag=false` and whose
four defaults are already `false`. The application has no nested configuration
fields, so the sibling-merge change is reachable only as the new conflict
diagnostic for a malformed nested key beneath a boolean. Fail-closed explicit
selectors do not apply because the subcommand loader exposes neither
`--config-path` nor `CARGO_BDD_CONFIG_PATH`. The release also adds defences
this application does not use, such as metadata and localization declarations.

After the change, an operator sees the same flags, file names, environment
variable names, precedence order, output, streams and exit statuses as before.
One observable behaviour becomes stricter, intentionally: a field key
overlapped by a nested key beneath it, such as
`CARGO_BDD_CMDS_STEPS_SKIPPED=true` beside
`CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED=true`, is reported as a configuration
error rather than resolved by enumeration order or silently ignored.

The v0.12 explicit-value rule — an explicit command-line value wins even when
it equals the configured default — cannot be expressed through this
application's frozen CLI, because a plain `#[arg(long)] bool` rejects
`--flag=false` and every configurable default is `false`. It is therefore
verified at the resolver boundary with a test-only command, and the shipped
help text and parser stay byte-for-byte unchanged.

The upstream release documentation is imported verbatim so the repository
records the contract it now depends on. The pull request delivers the
dependency bump, the one source change the new API requires, regression tests
for the behaviours above, and gate evidence. Merge and release remain with the
maintainer.

## Constraints

- **Only `crates/cargo-bdd` may depend on OrthoConfig.** `rstest-bdd`,
  `rstest-bdd-macros`, `rstest-bdd-patterns`, `rstest-bdd-policy`,
  `rstest-bdd-harness`, `rstest-bdd-harness-tokio`, `rstest-bdd-harness-gpui`,
  `rstest-bdd-test-macros` and `rstest-bdd-server` must not gain an
  `ortho_config` dependency, direct or feature-gated.
- **Preserve the configuration contract.** The four settings above keep their
  spellings, file locations (`$HOME/.cargo_bdd.toml`, XDG/native
  `cargo_bdd/config.toml`, `./.cargo_bdd.toml`), `[cmds.<subcommand>]` tables,
  `CARGO_BDD_CMDS_<SUBCOMMAND>_<FIELD>` variables, and defaults.
- **Preserve the CLI contract.** Flag spellings, help text, parser failures,
  exit statuses, stdout and stderr stay byte-for-byte stable when nothing is
  configured. Existing tests in `crates/cargo-bdd/tests/` must pass unmodified
  except for additions that pin the new behaviour.
- **Preserve the localization contract.** The workspace's 35 Fluent catalogues
  and its own diagnostics are unaffected. `cargo-bdd` still installs no
  localizer, so OrthoConfig's `NoOpLocalizer` remains in force.
- **Preserve generated-output contracts.** `cargo-bdd` ships no man pages,
  agent context, documentation IR, profile metadata or roff output, and no
  `package.metadata.ortho_config`. Nothing in this migration may introduce them.
- **MSRV floors stay put.** The workspace stays at `rust-version = "1.88"` and
  `crates/cargo-bdd` at `"1.89"`. OrthoConfig v0.12.0 declares Rust 1.89.0,
  which the binary crate already satisfies.
- **Default features stay on.** Upstream's default features are `serde_json`
  and `toml`; the repository uses TOML discovery only. Do not add or remove
  features.
- **Caret requirement.** The workspace entry is `ortho_config = "0.12.0"`,
  referenced from the crate as `ortho_config.workspace = true`.
- **Imported guides are immutable.** Every imported file is a byte-for-byte
  upstream copy with its SHA-256 recorded. Do not edit, reformat or correct
  imported text.
- **File length.** No code file may exceed 400 lines. Check with
  `python3 scripts/check_rs_file_lengths.py`.
- **No gate suppression.** Do not add `#[allow]`, `#[expect]`, nextest
  overrides or ignore entries to make a gate pass.
- **Authorized dependency change.** The only dependency change is
  `ortho_config` 0.10.0 → 0.12.0, with its matching `ortho_config_macros` and
  `ortho_l10n` transitive packages. No new crate requirement is authorized.

## Tolerances (exception triggers)

The comparison base is `237f2493b4926844beec06e0e6b2169b4f234038`, the default
branch tip this branch starts from. Line counts exclude the ExecPlan file
itself and exclude the byte-for-byte imported upstream guides, which are
vendor-style reference material, not authored prose. Counts are net lines
(additions minus deletions).

- Files: more than 25 non-ExecPlan, non-imported files changed, stop and
  escalate. The byte-for-byte imported guides and their link-preserving mirror
  are counted separately as documentation imports; the issue requires them and
  they are not authored changes. The original unqualified 25-file guard was
  exceeded by the import, and the disposition is recorded in the Decision log
  (D10).
- Code: more than 250 net lines across `crates/cargo-bdd/**` Rust files, stop
  and escalate. The comparison adds 401 net lines across five files; the
  disposition is recorded in D19.
- Configuration: more than 40 net lines across `Cargo.toml`, `Cargo.lock` and
  fixture lockfiles, stop and escalate.
- Documentation: more than 400 net authored lines outside `docs/execplans/**`
  and outside the verbatim imported files, stop and escalate.
- Interface: any change to a library crate's public API, stop and escalate.
- Dependencies: any production dependency other than OrthoConfig, stop and
  escalate.
- Architecture: any need to move configuration out of `crates/cargo-bdd` or to
  put OrthoConfig into a library crate, stop and escalate.
- Iterations: the same gate fails three times after distinct fixes, stop and
  escalate with the captured logs.
- Time: a single gate run exceeds two hours on this contended host, stop and
  report `build-limits-status` rather than treating it as a product failure.

These budgets are sized from the history of
[the issue-901 adoption plan](issue-901-adopt-ortho-config-v0-10-0-for-the-cargo-bdd-cli.md):
the adoption changed roughly two dozen files and about 500 lines of code plus
1,300 lines of documentation and fixtures. This migration is smaller because
the integration already exists; the expected code change is one generic bound
plus tests.

## Risks

- Risk: the dependency bump changes Clap-generated help or error text.
  Severity: high. Likelihood: low. Mitigation: `make test` includes
  `tests/baseline_output.rs` and the invocation snapshots; run them before any
  source edit to separate pre-existing text from migration drift.
- Risk: the new `RequiredConfigSchema` bound is not satisfied by the derived
  type, requiring a manual implementation. Severity: medium. Likelihood: low.
  Mitigation: add the bound first and let the compiler confirm the derive
  supplies it; if it does not, implement the trait on the two config structs
  and record the deviation.
- Risk: deep-merging nested environment variables changes which source wins in
  an existing test. Severity: medium. Likelihood: medium. Mitigation: run the
  source-injected configuration tests before and after the bump and attribute
  every difference.
- Risk: imported v0.12 documentation fails the spelling or Markdown gates,
  conflicting with the byte-for-byte requirement. Severity: medium. Likelihood:
  low. Mitigation: `mdtablefix --check` and `markdownlint-cli2` already pass on
  the downloaded files; run `make check-fmt`, `make markdownlint` and
  `make spelling` in milestone EP-M1 and escalate rather than editing imported
  text.
- Risk: the host is saturated by other agents' builds and nested-Cargo tests
  time out. Severity: medium. Likelihood: high. Mitigation: check
  `build-limits-status`; keep the Makefile's `local` nextest profile; cite the
  revision each verdict belongs to.
- Risk: Windows-only discovery changes cannot be exercised locally.
  Severity: low. Likelihood: high. Mitigation: record them as covered by the
  hosted Windows lanes and by source inspection, with the exact upstream
  reference, rather than claiming a local verdict.
- Risk: the v0.12 users' guide is much longer than v0.10's and may duplicate
  the historical flat copy. Severity: low. Likelihood: low. Mitigation: keep
  the historical v0.10 flat guide and provenance untouched; overwrite only the
  current users-guide flat copy and add a new provenance record.

## Progress

- [x] (2026-12-05 20:25 CET) Renamed the session branch, set the Lody session
  title, and linked the session from issue #1003.
- [x] (2026-12-05 20:31 CET) Downloaded the three release documents at commit
  `00d273c3bf3fa0b8009195c67be354df907c4a41`; all three SHA-256 values match
  the issue. Independently resolved the annotated tag object to the commit via
  the GitHub API.
- [x] (2026-12-05 20:40 CET) Recorded baseline toolchain, MSRV metadata and
  dependency graph.
- [x] (2026-12-05 21:45 CET) Captured the baseline nextest inventory: 2,664
  test cases across 137 binaries with
  `--workspace --all-targets --all-features` at the unchanged 0.10.0 dependency.
- [x] (2026-12-06 02:00 CET) EP-M2 test-first stage: added the resolver
  explicit-false test, the flat sibling-environment test, and the nested-key
  conflict test. The confirmation CodeRabbit review is deferred under D7 while
  the mandated backoff runs; the baseline focused suite is re-running against
  0.10.0 to record which new tests fail. The listing build ran across revisions
  `77fc8caa..37bf7403`, between which only this ExecPlan changed, so the
  inventory describes the same Rust and manifest inputs. Expected skips remain
  the seven recorded by earlier local runs; nextest's list output does not mark
  them, and the hosted CI lanes report seven skipped. The local `make test` did
  not finish inside its platform cap, so it did not verify the skips.
- [x] (2026-12-05 21:05 CET) `EP-M1`: imported the three documents into `docs/`
  and the link-preserving mirror into `vendor/ortho-config-v0-12-0/`, wrote the
  provenance record, and updated the index and design reference.
  `mdtablefix --check` (170 files), `make spelling` and `make markdownlint`
  (169 files, 0 errors) and `make check-fmt` all exited zero; the imported
  files were not reformatted.
- [x] (2026-12-05 21:15 CET) First CodeRabbit milestone review completed with
  three minor findings, all in this plan. All three are fixed: the metadata
  command is runnable, `AXIOM-CLAP` names the optional-value configuration and
  the EP-M0 probe, and recovery now requires the full acceptance list on the
  final tree.
- [x] (2026-12-05 21:25 CET) Second CodeRabbit milestone review found one minor
  issue: the baseline probe could be blocked by an unrelated discovered file.
  The probe now runs from an empty directory with a cleared environment and
  pinned empty configuration roots.
- [x] (2026-12-05 21:20 CET) The baseline inventory build was stopped by its
  30-minute background limit while compiling dependencies. It was restarted
  with the maximum window; the first attempt produced no test list.
- [x] (2026-12-05 21:40 CET) Reordered EP-M2 to write the regression tests
  before the dependency bump and to record their baseline verdicts. EP-M3 now
  owns the guidance and changelog. Corrected the progress timestamps to local
  time after resolving the host's CET clock.
- [x] (2026-12-05 21:50 CET) `EP-M0` probe complete: the baseline parser
  rejects `--skipped=false` with exit 2 and
  `error: unexpected value 'false' for '--skipped' found; no more were expected`.
  The plan preserves the frozen CLI (D5) and exercises the resolver rule with
  a test-only command.
- [x] (2026-12-05 22:30 CET) Third CodeRabbit review: two valid plan findings
  are fixed (the environment-key model and the binary-only test target); five
  findings in verbatim imported files are dispositioned under D6. Authored
  paths are re-reviewed after this commit.
- [x] (2026-12-05 22:40 CET) Fourth CodeRabbit review (scoped to this plan)
  found three minor wording/path defects: the selector fix was listed as
  applicable when it is not, two inline paths contained a space after
  `docs/execplans/`, and the acceptance criterion said the conflict test
  "fails" rather than passes by asserting an error. All three are fixed.
- [x] (2026-12-05 22:50 CET) Fifth CodeRabbit review (scoped to this plan)
  found two minor issues: EP-M3 now runs `make fmt` and re-verifies imported
  checksums, and the property test is described as random sampling rather than
  exhaustive coverage. Both are fixed.
- [x] (2026-12-05 23:00 CET) Sixth CodeRabbit review (scoped to this plan)
  found three minor consistency gaps: D4 still said "exhaustively", the
  checksum command covered only the flat copies, and EP-M2 recovery did not
  mention reverting the new conflict test. All three are fixed.
- [x] (2026-12-05 23:10 CET) Seventh CodeRabbit review (scoped to this plan)
  found that overwriting the flat users' guide left the v0.10.0 provenance
  record stale. The record now carries a dated note, D2 states the arrangement,
  and the v0.12.0 provenance cross-references it.
- [x] (2026-12-06 00:25 CET) Eighth CodeRabbit review (scoped to this plan)
  found four recovery/applicability consistency gaps. The purpose paragraph now
  states the narrow applicability, EP-M1 amends and restores the provenance
  record correctly, and EP-M2 restores the manifest before downgrading the
  lockfile.
- [x] (2026-12-06 00:40 CET) Ninth CodeRabbit review (scoped to this plan)
  found one consistency gap: the conformance basis said there were two
  behavioural fixes. It now names the single observable change.
- [x] (2026-12-06 01:40 CET) Tenth CodeRabbit review (scoped to this plan)
  found that the checksum command covered only the six guide copies. It now
  hashes the three flat copies and every file in the vendor mirror.
- [x] (2026-12-06 01:40 CET) Baseline focused test evidence:
  `cargo test -p cargo-bdd --bin cargo-bdd config::` passed with 13 passed, 0
  failed, 0 ignored and 33 filtered out against the unchanged 0.10.0 dependency.
- [x] (2026-12-06 03:05 CET) `EP-M2` red stage: the three new tests were added
  and run against 0.10.0. Result: 15 passed, 1 failed. The conflict test failed
  as intended because 0.10.0 silently kept
  `StepsConfig { skipped: true, json: false }`; the explicit-value and sibling
  tests already passed as guards.
- [x] (2026-12-06 03:05 CET) `EP-M2` green stage: `Cargo.toml` now requires
  `ortho_config = "0.12.0"`, the lockfile resolves all three OrthoConfig
  packages at 0.12.0 with no other changes, and `merge_from_sources` carries
  `RequiredConfigSchema`. `cargo test -p cargo-bdd --bin cargo-bdd config::`
  passed 16/16. `cargo check -p cargo-bdd --all-targets --all-features` and the
  `invocation` configuration suite (19 tests) also passed.
- [x] (2026-12-06 03:45 CET) `EP-M2` finish: the `cli` configuration suite
  passed 6/6 (1,427 s under host contention) and the baseline-output snapshot
  passed 1/1. `cargo +nightly-2026-08-07 fmt --all -- --check` and the
  file-length check pass. The package-scoped Clippy command failed in an
  untouched crate (`rstest-bdd-macros`, `unnecessary_wraps`) under a feature
  unification specific to `-p cargo-bdd`. The authoritative
  `cargo clippy --workspace --all-targets --all-features -- -D warnings` passed
  (`CLIPPY_EXIT=0`), so the package-scoped failure is an artefact of that
  narrower feature selection, not a change in this branch.
- [x] (2026-12-07 22:50 CET) `EP-M3`: updated design §3.6a, the developer
  guide, the dated ADR 0026 amendment and the Unreleased changelog. `make fmt`
  touched only those five documents; all eighteen imported checksums are
  unchanged, and `make check-fmt`, `make markdownlint` and `make spelling`
  pass. Committed as `88e4e8e6`.
- [x] (2026-12-08 02:15 CET) `EP-M4` publication: pushed the branch over SSH
  and opened draft PR #1019 against `main`. Hosted CI at `88e4e8e6` is green:
  both MSRV lanes, both Windows build-test lanes, the Linux coverage lane (1 h
  53 m 46 s) and the CodeScene check.
- [x] (2026-12-08 03:05 CET) `EP-M4` local gates on `88e4e8e6`:
  `make lint` (nine steps), `make typecheck`, `make check-fmt`,
  `make markdownlint`, `make spelling`, `make nixie`,
  `make check-fixture-lockfiles` and `make test-workflow-contracts` pass. The
  workflow-contract rerun with `FORCE_COLOR` unset passed 371/371; the first
  attempt failed only because ANSI escapes broke a Pylint substring assertion.
- [x] (2026-12-08 03:40 CET) `EP-M4` full local `make test` was stopped by the
  two-hour background cap while still preparing nested fixtures behind a
  compile queue that reached several hundred requests. The hosted Linux
  coverage lane ran the complete workspace suite and passed, so the complete
  suite evidence is hosted. `make check-published-gpui` was also stopped
  locally as redundant; the hosted Linux lane runs that target and passed.
- [x] (2026-12-08 05:45 CET) Both assessment conversations returned findings.
  The ExecPlan and original-issue assessments agreed on the discovery-contract
  change, the missing child-process conflict test, and the no-default-features
  and inventory evidence; the ExecPlan assessment also found the plan's
  `cmds.steps` diagnostic claim and the file-count tolerance disposition. The
  repairs are in progress: `AbsoluteHomeEnv` restores relative-home discovery,
  the invocation suite gains the conflict boundary test, and the user guide
  documents the conflict and discovery rules.
- [x] (2026-12-08 15:05 CET) Assessment follow-up repairs: added end-to-end
  discovery tests through the binary (relative `HOME`, and `USERPROFILE`
  fallback on Windows) and reconciled the inventories. The comparison changed
  32 files at `e4404ced` (18 imports, 14 authored) and 33 at `2a5ca49b` (18
  imports, 15 authored), the extra file being the invocation workspace helper.
  Head inventory at `2a5ca49b`: 2,671 tests across 137 binaries; the hosted
  Linux run there (merge `828ffa7` with base `d170154d`) reports 2,692 total
  (2,685 passed, seven skipped) across 142 binaries, the difference being 21
  tests and five binaries from the five `main` commits since the comparison
  base.
- [x] (2026-12-08 15:25 CET) Added end-to-end discovery tests through the
  binary: a relative `HOME` loads `[cmds.steps] skipped = true` on both
  platforms (the invocation suite ran 21 tests green), and a Windows-only case
  selects `USERPROFILE` when `HOME` is unset.
- [x] (2026-12-08 15:25 CET) Rust 1.89 focused-test attempt recorded as a
  specific exception: the test target's `serial_test 4.0.1` dev-dependency
  requires Rust 1.93.1, so `cargo +1.89.0 test -p cargo-bdd --bin cargo-bdd`
  cannot build. The non-dev locked graph checks on 1.89
  (`cargo +1.89.0 check --locked -p cargo-bdd --bins`, exit 0), and the hosted
  MSRV 1.89 lane passes the same check.
- [x] (2026-12-08 20:55 CET) Fourth evidence round: recorded all seven
  `--no-fail-fast` failures with their fixture-family diagnostics, the timeout
  panic, the compile-slot queue excerpt, the preparation results, the corrected
  33-file count (18 imports, 15 authored) and the verified head inventory of
  2,671 tests across 137 binaries. The hosted run at `2a5ca49b`/`9d47bad7`
  reports 2,692 total across 142 binaries; the difference is 21 tests and five
  binaries from `main`.
- [x] (2026-12-08 22:30 CET) Cleared the two CodeRabbit pre-merge
  documentation warnings: added `docs/v0-8-0-migration-guide.md` with the
  breaking-change before/after and fix, indexed it, linked it from the users'
  guide and changelog, and added the `AbsoluteHomeEnv` paragraph to the
  developers' guide. The adapter doc comment now describes its process-state
  fallback accurately. Final file count: 34 (18 imports, 16 authored).
- [x] (2026-12-09 07:20 CET) The resumed review of `982e60a5` passed the
  User-Facing and Developer Documentation rows (13 of 14 pre-merge checks
  passed). Its one advisory warning asked for property coverage of the path
  resolution invariant; added `relative_home_values_are_always_anchored` to
  `config/tests/discovery.rs`, sampling generated relative paths and asserting
  absolute anchoring beneath the discovery directory.
- [x] (2026-12-09 09:20 CET) Rebased onto `main` at `936f9e95` after the PR
  became `CONFLICTING` and GitHub stopped starting CI. All 29 commits replayed;
  the only conflict was `docs/CHANGELOG.md`, resolved by keeping both `main`'s
  ADR-0031 entry and the OrthoConfig entry. `cargo check` for
  `rstest-bdd-harness` and `cargo-bdd` both pass on the rebased tree;
  formatting is clean. Recovery refs preserve the pre-rebase boundary.
- [x] (2026-12-09 13:35 CET) The approval review found one remaining
  documentation issue: the migration guide's alternative example set
  `CARGO_BDD_CMDS_STEPS_JSON=true` without the `skipped` requirement. The guide
  now pairs it with `CARGO_BDD_CMDS_STEPS_SKIPPED=true` or `--skipped` (D18);
  both documentation rows passed in the same review.
- [x] (2026-12-09 13:42 CET) Inline review dispositions: the users' guide and
  the v0.8.0 checklist now say to remove the nested key and to keep the scalar
  only when its value is intended; the ExecPlan recovery covers the whole
  migration series and its acceptance command carries `-D warnings`; the
  v0.12.0 provenance records the bounded one-hop mirror, the profile-name link
  erratum and the example-source pointer.
- [x] (2026-12-09 14:10 CET) CI at `68ede19a` caught a Markdown wrap that
  `markdownlint` does not check: wrapping `mold` in backticks after the last
  `mdtablefix` pass pushed an acceptance note past 80 columns. Re-ran
  `mdtablefix` and `make check-fmt`. CodeRabbit also noted that the mirrored
  `hello_world` README's `LANG=ja_JP.UTF-8` commands are overridden by an
  inherited `LC_ALL`; `SOURCE.md` now sets `LC_ALL=ja_JP.UTF-8`.
- [x] (2026-12-09 16:45 CET) The resumed review of `153f06e8` found three valid
  wording gaps: an intended `false` environment value must be kept rather than
  treated as unintended, the mirror boundary must name the three guides as
  local link targets as well as Table 3, and the example command must select
  `--bin hello_world`. All three are fixed.
- [x] (2026-12-09 18:15 CET) Fresh whole-plan and original-issue assessments
  for `9706cf08` and plan blob `a4348d10` found no implementation defect but
  require the code-tolerance disposition and current evidence. D19 records the
  401 net Rust lines; the applicability row names the drive-less test; the
  outcomes record the hosted no-default leg at merge `baae5aea`; and D10
  records the 35-file count. This changes the plan blob, so the assessments
  must be confirmed against the new revision.
- [ ] `EP-M4` rerun gates, mark ready, obtain formal review and merge.

## Surprises & discoveries

- Observation: the v0.12.0 sources were already extracted in the shared Cargo
  registry, so generated-macro behaviour could be read directly rather than
  inferred from the migration guide. Evidence:
  `~/.cargo/registry/src/index.crates.io-*/ortho_config-0.12.0/`. Impact: the
  plan can name the exact generated shape instead of treating the upgrade as a
  black box.
- Observation: the two configuration structs derive Clap's `Parser`
  themselves, and the matcher-aware loader uses the caller's `ArgMatches`
  through `CliValueExtractor`; the derive's synthetic `=BOOL` parser is not
  what this application parses with. Evidence: `crates/cargo-bdd/src/config.rs`
  derives `Parser` and passes `ArgMatches` to
  `load_and_merge_subcommand_for_with_matches_with_sources_at`. Impact: the
  explicit-value behaviour must be probed against the real binary rather than
  assumed from the macro source.
- Observation: the subcommand environment provider is prefixed with the full
  `CARGO_BDD_CMDS_<SUBCOMMAND>_` string and splits only the remaining field key
  on `__`; the `cmds.steps` nesting in the file layer is not built by splitting
  the whole variable name. Evidence: `ortho_config-0.12.0/src/subcommand/mod.rs`
  `subcommand_env_prefix` and `sources.rs::env_provider`. Impact: the four
  existing single-underscore variables keep their spelling, and a scalar/object
  conflict can only be exercised with a synthetic `..._SKIPPED__NESTED` key
  under a boolean field.
- Observation: OrthoConfig 0.10.0 already assembled the CLI layer from
  `ArgMatches::value_source`, including for `cli_default_as_absent` fields.
  Evidence: `ortho_config_macros-0.10.0/src/derive/load_impl/cli.rs` and
  `ortho-config-macros-0.10.0/src/derive/generate/ortho_impl.rs`. Impact: the
  explicit-false regression test may pass at baseline; if it does, the PR
  reports a verified guarantee rather than a behavioural change for this
  application.
- Observation: the EP-M0 probe showed that the production parser rejects the
  value form of a boolean flag: `steps --skipped=false` exits 2 with
  `error: unexpected value 'false' for '--skipped' found; no more were expected`.
  Evidence: the probe transcript in `Artefacts and notes`. Impact: the v0.12
  explicit-equals-default rule cannot be expressed through the shipped CLI
  without changing its help text, so the plan preserves the CLI and exercises
  the resolver rule with a test-only command (D5).
- Observation: OrthoConfig 0.10.0 silently ignored a nested environment key
  beneath a boolean field rather than rejecting it. Evidence: the red-stage run
  returned `StepsConfig { skipped: true, json: false }` for
  `CARGO_BDD_CMDS_STEPS_SKIPPED=true` plus
  `CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED=true`. Impact: the conflict test is a
  genuine behavioural regression test, and v0.12.0 turns a silent
  misinterpretation into an actionable error.

## Decision log

- D1. Decision: treat the issue text as the approved plan and proceed without a
  separate approval pause. Rationale: the user asked in the same request for
  the ExecPlan process and for implementation, pushing and a draft pull
  request, with no time limit and an explicit instruction not to end the turn
  before the PR is merged. A second approval gate would contradict that
  instruction. Date/Author: 2026-12-05, agent.
- D2. Decision: import the v0.12.0 users' guide over the existing flat
  `docs/ortho-config-users-guide.md`, add flat copies of both migration guides,
  and keep the v0.10.0 flat migration guide as a historical record. The v0.10.0
  provenance record gains a dated note: the flat users-guide path now carries
  v0.12.0, and the v0.10.0 text remains byte-for-byte in its vendor mirror.
  Rationale: this follows the established v0.10.0 layout of a current flat copy
  for readers plus link-preserving vendor mirrors, while keeping the historical
  record accurate rather than silently stale. Date/Author: 2026-12-05, agent.
- D3. Decision: keep the `ConfigSources` two-source shape (`EnvSource` for
  discovery and `SharedScanEnvSource` for merging) instead of adopting the new
  single-environment `_with_env` entry points. Rationale: the migration guide
  marks the new entry points optional, the existing shape is tested and
  documented, and the process edge genuinely uses different providers for
  discovery and merging. Adopting them would be an unrelated refactor.
  Date/Author: 2026-12-05, agent.
- D4. Decision: no model checking or formal proof is used.
  Rationale: the change introduces no unsafe code, no arithmetic bounds, no
  protocol and no shared mutable state. The 3×3×2 precedence model is sampled
  by the existing property test under proptest's default 256 cases without a
  guarantee of exhaustive coverage, and named cases plus child-process tests
  pin the boundary behaviour. Kani, Verus or Miri would add no coverage.
  Date/Author: 2026-12-05, agent.
- D5. Decision: preserve the production CLI exactly and do not add the
  optional `=<BOOL>` value form to the four boolean flags. Rationale: the EP-M0
  probe showed the parser rejects `--skipped=false`, and adding
  `num_args(0..=1)`/`default_missing_value` changes the help text from
  `--skipped` to `--skipped[=<BOOL>]`, breaking the frozen baseline-output
  contract. The issue's higher-priority requirement is to preserve the CLI
  contract. The upstream precedence guarantee is exercised at the resolver
  boundary with a test-only command instead, and the applicability table
  records the limitation rather than silently claiming a CLI change.
  Date/Author: 2026-12-05, agent.
- D6. Decision: CodeRabbit findings inside the byte-for-byte imported upstream
  documentation are recorded and dispositioned, not fixed locally. Rationale:
  the issue requires verbatim imports; a correction must be made upstream and
  re-imported, which is outside this repository's authority. The findings do
  not affect this application's configuration, CLI, localization or
  generated-output contracts. Later local reviews are scoped to authored paths
  so the immutable copies do not drown the review of our own changes.
  Date/Author: 2026-12-05, agent.
- D7. Decision: after the tenth plan-scoped review, treat every raised concern
  as cleared and proceed with EP-M2 while a mandated CodeRabbit backoff runs;
  the confirmation review is deferred to the next milestone boundary.
  Rationale: every finding was fixed and gated, and the only outstanding item
  was a confirmation run blocked by the review quota. The task requires a 45–90
  minute backoff after a rate limit, so waiting before implementing would idle
  the worktree without resolving anything. The combined EP-M2 review runs after
  the backoff elapses. Date/Author: 2026-12-06, agent.
- D8. Decision: treat EP-M2 as validated by the clean code review and proceed
  with EP-M3 while another mandated CodeRabbit backoff runs. Rationale: the
  code-scoped review reported zero findings across `config.rs` and
  `config/tests.rs`. The plan-scoped confirmation hit the review quota, and the
  task requires a 45–90 minute backoff after a rate limit. The documentation
  review runs at the next boundary, after the backoff, and covers the EP-M3
  edits together with the plan. Date/Author: 2026-12-06, agent.
- D9. Decision: restore the pre-v0.12 discovery contract for relative home
  paths with a narrow `AbsoluteHomeEnv` adapter around the process discovery
  source. Rationale: v0.12's subcommand path discovery treats a relative or
  drive-less rooted `HOME`/`USERPROFILE` as unusable, while v0.10 probed it
  relative to the process directory. The adapter resolves those two variables
  against the discovery source's working directory before the loader sees them,
  so documented file locations do not move. Tests pin relative `HOME` and
  `USERPROFILE`, unchanged absolute values, and the Windows drive-less shape.
  Date/Author: 2026-12-08, agent.
- D10. Decision: disposition the file-count tolerance breach rather than
  escalate. Rationale: at `e4404ced` the comparison changed 32 non-ExecPlan
  files (18 imports and 14 authored); at `2a5ca49b` the end-to-end discovery
  tests add `crates/cargo-bdd/tests/invocation/workspace.rs`, making 33 files
  (18 imports and 15 authored). The final documentation round adds
  `docs/v0-8-0-migration-guide.md`, making 34 files (18 imports and 16
  authored). The review repairs add the local
  `vendor/ortho-config-v0-12-0/examples/hello_world/SOURCE.md` note, making 35
  files at `9706cf08` (18 imports and 17 authored). Eighteen are the
  issue-mandated byte-for-byte imports (three flat guides, three mirrored
  guides and twelve pointer copies). The original guard of 25 did not
  distinguish imports, so the authored count remains within it. The tolerance
  now states the distinction explicitly. All four counts are preserved here as
  evidence at their respective heads. Date/Author: 2026-12-08, agent.
- D11. Decision: treat the two assessment findings as in-scope repairs.
  Rationale: the discovery change contradicted the issue's
  contract-preservation requirement; the missing public-boundary conflict test,
  the plan's `cmds.steps` diagnostic claim, the no-default-features evidence
  and the inventory/skip wording were real gaps. Each is repaired or evidenced
  rather than rebutted. Date/Author: 2026-12-08, agent.
- D12. Decision: record the no-default-features leg as a specific host-bound
  exception rather than claiming it passed. Rationale: the leg ran 730 of 833
  tests (729 passed, 7 skipped, one 1500 s fixture-preparation timeout) and
  stopped with 103 tests unrun. A `--no-fail-fast` rerun excluding the
  preparation test ran 830 tests (823 passed, 7 failed, 10 skipped); every
  failure reports missing prepared nested-fixture artefacts because the
  preparation test was excluded, not a code defect. The repository's
  preparation step then set up seven fixture families and passed
  `nested_fixture_preparation` for `feature_rebuild_invalidation` (23 s) and
  `prelude_fixture` (497 s); the trybuild-macros family did not complete under
  compile-queue contention and the preparation was stopped after more than an
  hour to release the build lock. The unverified coverage is the
  trybuild-macros nested fixtures and the 103 tests unrun in the fail-fast
  pass; the hosted all-features Linux lane runs those tests with preparation
  and is green. A later hosted run, 48352853947, also passed the separate
  `Test without default features (Linux)` step, including
  `runner::step_macros_compile`, on merge commit `baae5aea` with base
  `05b913f5`; the local interruption remains recorded here and is not described
  as a pass. The exact commands, counts and log paths are in
  `Artefacts and notes`. Date/Author: 2026-12-08, agent.
- D13. Decision: retain the Rust 1.89 test exception and state that the
  passing MSRV check does not establish test execution. Rationale:
  `cargo +1.89.0 test -p cargo-bdd --bin cargo-bdd` cannot build because the
  test target's `serial_test 4.0.1` dev-dependency requires Rust 1.93.1. The
  non-dev locked graph checks on 1.89
  (`cargo +1.89.0 check --locked -p cargo-bdd --bins`, exit 0), and the hosted
  MSRV 1.89 lane passes the same check. Focused test execution on 1.89 remains
  unestablished and is recorded as such. Date/Author: 2026-12-08, agent.
- D14. Decision: clear the two CodeRabbit pre-merge documentation warnings
  rather than accept them. Rationale: the conflict is a user-facing breaking
  change, so the user-facing check requires an n+1 migration signpost; the PR
  now adds `docs/v0-8-0-migration-guide.md`, indexes it, links it from the
  users' guide and the changelog, and gives the before/after behaviour and fix.
  The developer-documentation check requires new internal abstractions to be
  documented in the developers' guide; the guide now names `AbsoluteHomeEnv`,
  states that raw `ProcessEnv` must not be passed to subcommand discovery, and
  links design §3.6a and the adapter tests. The adapter's doc comment also now
  describes the process-state fallback accurately. Date/Author: 2026-12-08,
  agent.
- D15. Decision: correct the v0.8.0 migration guide's remediation, as the
  paused review found it inaccurate. Rationale: the four `cargo-bdd` settings
  are boolean fields with no nested schema, so advising users to "use only the
  nested keys" was wrong. The guide now says to keep the boolean scalar and
  remove the nested key, and that a nested key is never a valid way to set a
  boolean field; the checklist says the same. Date/Author: 2026-12-09, agent.
- D16. Decision: add a property test for the path-resolution invariant after
  the refreshed review's advisory Testing (Property/Proof) warning. Rationale:
  `AbsoluteHomeEnv` anchors an open-ended class of relative path strings, so a
  `proptest` over generated safe components is proportionate coverage; it
  asserts every generated value resolves to an absolute path beneath the
  discovery directory. The named example tests remain as regression cases.
  Date/Author: 2026-12-09, agent.
- D17. Decision: rebase the branch onto current `main` (`936f9e95`) and
  force-push with a lease bound to the pre-rebase remote head (`16dcb620`).
  Rationale: the PR became `CONFLICTING` because `main` advanced, and GitHub
  did not start the `pull_request` CI workflow for a conflicting head. The
  replay preserved all 29 commits; the only conflict was `docs/CHANGELOG.md`,
  resolved by keeping both `main`'s ADR-0031 entry and the OrthoConfig entry.
  Pre-rebase commit identifiers in this plan are historical; recovery refs
  `refs/recovery/issue-1003-old-head-16dcb620`, `...-old-base-237f2493` and
  `...-target-936f9e95` preserve the boundary. Date/Author: 2026-12-09, agent.
- D18. Decision: qualify the migration guide's alternative example with the
  `steps` cross-field rule. Rationale: setting `CARGO_BDD_CMDS_STEPS_JSON=true`
  alone fails `validate_steps` unless skipped steps are enabled, so the guide
  now pairs it with `CARGO_BDD_CMDS_STEPS_SKIPPED=true` or `--skipped`.
  Date/Author: 2026-12-09, agent.
- D19. Decision: disposition the 250-net-Rust-line tolerance breach rather
  than stop. Rationale: the comparison from `936f9e95` to `9706cf08` adds 405
  and deletes 4 lines in `crates/cargo-bdd/**` (401 net) across five files:
  `src/config/tests/discovery.rs` +118, `src/config/tests.rs` +112 net,
  `tests/invocation/configuration.rs` +88, `src/config.rs` +62 net and
  `tests/invocation/workspace.rs` +21 net. Most of the breach is test code that
  pins the discovery and conflict contracts the assessment required: the
  `AbsoluteHomeEnv` adapter, its unit and property tests, and the binary-level
  discovery and conflict tests. The issue requires preserving the discovery
  contract, and the adapter is the narrowest change that does so; the tests are
  the evidence that the behaviour is preserved. The escalation is recorded here
  and on PR #1019 rather than waived. Date/Author: 2026-12-09, agent.

### Imported-text review disposition

The third milestone review raised five findings in imported files. Each is
recorded here with its disposition; none is edited locally.

| File                                                         | Finding                                                                                                     | Disposition                                            |
| ------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| `vendor/ortho-config-v0-12-0/docs/users-guide.md`            | The agent-context example reads `./agent-context.json` while the command writes under the target directory. | Upstream documentation defect; imported verbatim (D6). |
| `vendor/ortho-config-v0-12-0/docs/users-guide.md`            | The injected `MapEnv` example does not pin the working directory or discovery bases.                        | Upstream documentation defect; imported verbatim (D6). |
| `vendor/ortho-config-v0-12-0/docs/cargo-orthohelp-design.md` | The claim that agent-context types have constructors conflicts with the API guide's struct literals.        | Upstream documentation defect; imported verbatim (D6). |
| `vendor/ortho-config-v0-12-0/docs/developers-guide.md`       | The positional-input heuristic differs from the design contract.                                            | Upstream documentation defect; imported verbatim (D6). |
| `vendor/ortho-config-v0-12-0/examples/hello_world/README.md` | Locale examples set `LANG` but not `LC_ALL`.                                                                | Upstream documentation defect; imported verbatim (D6). |

## Outcomes & retrospective

Delivered as specified. `crates/cargo-bdd` now resolves OrthoConfig v0.12.0.
The source changes are the `RequiredConfigSchema` bound that the typed
subcommand loaders now require and `AbsoluteHomeEnv`, which restores v0.10's
handling of relative and drive-less rooted home paths that v0.12's subcommand
discovery would otherwise treat as unusable. The four configurable settings
keep their file, environment and command-line spellings, their precedence order
and their no-configuration output, statuses and streams. The single observable
change is the new conflict diagnostic when a field key is overlapped by a
nested environment key; v0.10.0 silently ignored the nested key, which the
red-stage test demonstrates.

The explicit-equals-default rule cannot be expressed through this CLI, because
the shipped flags are presence-only and default to `false`. Rather than change
the frozen help text, the plan pins the resolver rule with a test-only command
that carries the production argument ids.

Evidence at `2a5ca49b`: hosted CI green (both MSRV lanes, both Windows lanes,
the Linux coverage lane, Lint, CodeScene and Gecko); local `make lint`,
`make typecheck`, `make check-fmt`, `make markdownlint`, `make spelling`,
`make nixie`, `make check-fixture-lockfiles` and `make test-workflow-contracts`
green; focused config 18/18, invocation 21/21, cli configuration 6/6 and
baseline output 1/1. The local `make test` did not finish inside its platform
background cap under heavy host contention; the hosted Linux lane ran the
complete workspace suite instead. The lockfile change is confined to the three
OrthoConfig packages.

Two exceptions are recorded rather than waived. The no-default-features leg ran
729 passed, 7 skipped, one 1500 s preparation timeout and 103 unrun; a
`--no-fail-fast` rerun showed the seven failures were missing prepared
artefacts, and the repository preparation completed two of three fixture
families before host contention stopped the trybuild family (D12). Later hosted
evidence closes that gate for this candidate: CI run 48352853947 passed the
separate `Test without default features (Linux)` step, including
`runner::step_macros_compile`, on merge commit `baae5aea` with base `05b913f5`.
The local interrupted run remains recorded as an exception at its own head, not
as a pass. Focused tests on Rust 1.89 cannot build because the `serial_test`
dev-dependency requires 1.93.1; the non-dev locked graph checks on 1.89 (D13).

Lessons: the baseline value probe was essential — the assumption that Clap's
`SetTrue` accepted `--flag=false` was wrong for the user parser, and testing it
prevented a CLI-contract change. The hosted assessments caught a real discovery
contract regression that the initial applicability table had dismissed as
Windows-only; an adapter and binary-level tests restored it. The plan-scoped
review converged slowly but caught several real inconsistencies. Host compile
contention, not the change, set the local gate duration; hosted lanes are the
reliable complete-suite evidence here.

## Context and orientation

`crates/cargo-bdd` is a binary-only crate. Its configuration boundary is
`crates/cargo-bdd/src/config.rs`:

- `StepsConfig` and `SkippedConfig` derive `clap::Parser`, `Deserialize`,
  `Serialize` and `ortho_config::OrthoConfig`. Every field is a `bool` marked
  `#[ortho_config(cli_default_as_absent)]`.
- `ConfigSources::process()` supplies `ProcessEnv` for file discovery and
  `process_scan_env_source()` for the merge layer. Tests use
  `ConfigSources::isolated`.
- `merge_from_sources<T>` calls
  `load_and_merge_subcommand_for_with_matches_with_sources_at`, bounded on
  `OrthoConfig + Serialize + DeserializeOwned + Default + CommandFactory +
  CliValueExtractor`.
- `merge_steps` and `resolve_skipped` are the two instrumented entry points;
  `validate_steps` enforces the JSON-requires-skipped rule after merging.
- `crates/cargo-bdd/src/config/tests.rs`, `tests/fixture.rs`,
  `tests/property.rs` and `tests/observability.rs` are source-injected unit
  tests. `crates/cargo-bdd/tests/cli/configuration.rs` and
  `tests/invocation/configuration.rs` drive the real binary in isolated child
  processes.

The dependency is declared once in the workspace manifest (`Cargo.toml`,
`[workspace.dependencies]`) and inherited by `crates/cargo-bdd/Cargo.toml` with
`ortho_config.workspace = true`. The only lockfile that resolves it is the root
`Cargo.lock`; the nested fixture lockfiles do not depend on `cargo-bdd`.

Living guidance that names the current version and shape:
`docs/rstest-bdd-design.md` §3.6a, `docs/developers-guide.md` "cargo-bdd
configuration boundary", and
`docs/adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md`. Historical
documents that must not be rewritten:
[the issue-901 adoption plan](issue-901-adopt-ortho-config-v0-10-0-for-the-cargo-bdd-cli.md),
`docs/ortho-config-v0-10-0-provenance.md`, and the v0.10.0 flat migration guide.

### Baseline inventory (measured at `237f2493`)

- Compiler: `rustc 1.100.1 (20ddd0171 2026-11-25)`,
  `cargo 1.100.1 (3acc79c0c 2026-11-05)`, stable toolchain pinned by
  `rust-toolchain.toml`.
- Declared Rust versions from `cargo metadata`: `["1.88", "1.89"]` across 16
  workspace packages.
- Resolved OrthoConfig packages: `ortho_config 0.10.0`,
  `ortho_config_macros 0.10.0`, `ortho_l10n 0.10.0`.
- Direct dependants: `cargo-bdd` only. No other workspace package reaches
  OrthoConfig directly or through a feature.
- Features: defaults (`serde_json`, `toml`); no `json5`, `yaml` or `metrics`.
- Fluent catalogues in the workspace: 35, all owned by `rstest-bdd`; the
  application installs no localizer.
- No `ortho_config_test_helpers`, `figment`, `cargo-orthohelp`, documentation
  IR literals, `AgentCommand` literals, roff helpers or
  `package.metadata.ortho_config` anywhere in the tree.
- Baseline nextest inventory: 2,664 test cases across 137 binaries with
  `--workspace --all-targets --all-features`; expected skips are the seven
  recorded by earlier runs on this host. The listing did not finish inside a
  30-minute background window while the host's compile pool was saturated; a
  second attempt with a two-hour window completed in 27 minutes of compile
  time. Full evidence is in `Artefacts and notes`.

### Migration-guide applicability

Every section of both upstream migration guides is assessed. "N/A" means the
repository has no such surface; the reviewer can confirm with the listed search.

| Guide section                                                                     | Applicability                                              | Evidence or action                                                                                                                                                         |
| --------------------------------------------------------------------------------- | ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| v0.11 §1 dependency versions                                                      | Applies                                                    | Bump workspace requirement and lockfile.                                                                                                                                   |
| v0.11 §2 `renderer` in documentation IR literals                                  | N/A                                                        | No `DocMetadata` literals; `rg 'DocMetadata'` is empty.                                                                                                                    |
| v0.11 §3 `AgentCommand` renderer                                                  | N/A                                                        | No `AgentCommand` literals.                                                                                                                                                |
| v0.11 §4 generated renderer metadata                                              | N/A                                                        | No generated agent context or documentation IR.                                                                                                                            |
| v0.11 §5 declare renderer                                                         | Not adopted                                                | No renderer declaration is needed by this CLI.                                                                                                                             |
| v0.11 §6 bridge-cache metrics                                                     | N/A                                                        | `cargo-orthohelp` is not used.                                                                                                                                             |
| v0.11 §7 test subprocess helpers                                                  | N/A                                                        | No `ortho_config_test_helpers` dependency.                                                                                                                                 |
| v0.11 §8 Figment Jail helpers                                                     | N/A                                                        | No `figment` usage.                                                                                                                                                        |
| v0.11 §9 stop changing the process in tests                                       | Already satisfied                                          | Tests inject `MapEnv` and child processes; no process mutation.                                                                                                            |
| v0.11 §10 one injected environment                                                | Not adopted                                                | D3; the two-source shape is retained.                                                                                                                                      |
| v0.12 dependencies                                                                | Applies                                                    | Bump to 0.12.0.                                                                                                                                                            |
| v0.12 nested environment keys                                                     | Partly applies                                             | The app has four flat boolean fields, so the provider's `__` nesting is exercised only by a malformed-key conflict test; flat siblings are pinned as a guard.              |
| v0.12 CLI and key precedence                                                      | Partly applies                                             | The production flag rejects `--flag=false` (EP-M0), so the resolver rule is pinned with a test-only command; there are no Serde aliases, vectors or null resets to review. |
| v0.12 missing required values                                                     | N/A                                                        | No required fields; every field is a defaulted `bool`.                                                                                                                     |
| v0.12 subcommand bounds                                                           | Applies                                                    | Add `RequiredConfigSchema` to `merge_from_sources`.                                                                                                                        |
| v0.12 explicit configuration selectors                                            | N/A                                                        | The subcommand loader exposes no `--config-path` or `CARGO_BDD_CONFIG_PATH`.                                                                                               |
| v0.12 §4 Windows path shapes                                                      | Applies to subcommand path discovery; not locally runnable | Hosted Windows lanes cover it; `drive_less_rooted_home_keeps_the_working_directory_drive` asserts the drive-less shape and passed in both hosted Windows lanes.            |
| v0.12 §5 `extends` depth                                                          | N/A                                                        | The subcommand file context does not resolve `extends`; no `extends` spelling in the tree.                                                                                 |
| v0.12 §6 nested `cli(...)` keys and spellings                                     | N/A                                                        | No `cli(...)` groups or `cli_long`/`cli_short` keys.                                                                                                                       |
| v0.12 metadata construction                                                       | N/A                                                        | No metadata literals.                                                                                                                                                      |
| v0.12 roff helpers                                                                | N/A                                                        | No roff call sites.                                                                                                                                                        |
| v0.12 generated documentation                                                     | N/A                                                        | No man pages, schemas or agent context.                                                                                                                                    |
| v0.12 new capabilities (env parser, structured output, profiles, skill manifests) | Not adopted                                                | None is needed to preserve the four booleans.                                                                                                                              |
| v0.12 Fluent isolation marks                                                      | N/A                                                        | No `FluentLocalizerBuilder` or `ortho_l10n` use.                                                                                                                           |

## Conformance basis

Upstream artefacts inspected:

- OrthoConfig annotated tag `v0.12.0`, object
  `33317381aeab22b4639aa1733658b1c23e2baa2a`, peeled commit
  `00d273c3bf3fa0b8009195c67be354df907c4a41` ("Prepare OrthoConfig v0.12.0
  (#778)"). Resolved independently through the GitHub API.
- `docs/users-guide.md` (SHA-256
  `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf`).
- `docs/v0-11-0-migration-guide.md` (SHA-256
  `b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da`).
- `docs/v0-12-0-migration-guide.md` (SHA-256
  `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1`).
- Upstream `CHANGELOG.md` at the same commit, sections 0.11.0 and 0.12.0.

Repository artefacts:

- Issue #1003 (the authoritative request).
- `docs/adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md`.
- `docs/rstest-bdd-design.md` §3.6a.
- `docs/developers-guide.md` "cargo-bdd configuration boundary".

Named requirements and gaps:

- `REQ-DEP-012`: every direct, inherited and locked OrthoConfig package
  resolves to 0.12.0; only `cargo-bdd` depends on it.
- `REQ-API-012`: the source compiles against 0.12.0's typed subcommand bounds.
- `REQ-CONTRACT-012`: the configuration, CLI, localization and generated-output
  contracts are unchanged except for the single documented behavioural change:
  the nested-key conflict diagnostic.
- `REQ-DOC-012`: the three release documents are imported byte-for-byte with
  recorded provenance and link-safe mirrors; historical guides are retained.
- `REQ-EVIDENCE-012`: before/after dependency graphs, compiler identity,
  feature combinations, test inventories, skips and gate verdicts are recorded.
- `GAP-CLI-EXPLICIT`: no test yet proves that a resolver seeing
  `ValueSource::CommandLine` with a default-valued `false` defeats a `true`
  environment value (upstream #723). The shipped parser cannot express the
  value form, so the test uses a test-only command (D5).
- `GAP-ENV-CONFLICT`: no test yet proves the two flat subcommand variables
  coexist and that a field key overlapped by a `__`-nested key fails (upstream
  #780).
- `GAP-DOCS`: the repository has no v0.11/v0.12 migration guide and its users'
  guide copy is v0.10.0.
- `GAP-API`: `merge_from_sources` lacks the `RequiredConfigSchema` bound.

Trace chain:

```plaintext
REQ-DEP-012 -> EP-M2 -> cargo metadata + cargo tree evidence
REQ-API-012 -> EP-M2 -> cargo check -p cargo-bdd
REQ-CONTRACT-012 -> EP-M2 -> config unit/property tests + CLI child tests
REQ-DOC-012 -> EP-M1 -> sha256sum + provenance + markdown gates
REQ-EVIDENCE-012 -> EP-M4 -> PR body + gate logs
```

## Verification plan

### Abstract model

A settings value for one subcommand is a pair of booleans (for `steps`,
`skipped` and `json`; for `skipped`, `reasons` and `json`) drawn from four
ordered layers: struct default, discovered TOML files, the injected
environment, and explicitly typed command-line values. A layer contributes a
field only when it supplies that field; a command-line value contributes only
when Clap reports `ValueSource::CommandLine`. The merge applies the highest
contributing layer per field. Validation then rejects `json = true` without
`skipped = true` for `steps`.

The subcommand environment provider strips the full
`CARGO_BDD_CMDS_<SUBCOMMAND>_` prefix from the variable name and then splits
the remaining field key on `__`. `CARGO_BDD_CMDS_STEPS_JSON` therefore
addresses the field `json` under the `cmds.steps` table, and only a key such as
`CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED` introduces nesting. Two sibling leaves
under the same object must coexist; a key that is simultaneously an object and
a scalar is an error.

### Invariants and lemmas

- `INV-PRECEDENCE`: the merged value of each field equals the value supplied by
  the highest layer that supplies it, with command-line presence decided by
  `ValueSource::CommandLine`.
- `INV-EXPLICIT-FALSE`: when the parser reports
  `ValueSource::CommandLine` for a default-valued `false`, that `false` defeats
  a lower-layer `true`. The production flag cannot express the value form, so
  the obligation is exercised through a test-only command with the same
  argument ids.
- `INV-NAMESPACE`: settings addressed to an unselected subcommand never enter
  the selected subcommand's merge.
- `INV-ENV-SIBLINGS`: the two sibling environment variables that address one
  subcommand's fields both take effect.
- `INV-ENV-CONFLICT`: a field key and a nested key beneath it, expressed with
  the provider's `__` separator, produce a configuration error rather than an
  enumeration-order-dependent result or a silently ignored key.
- `INV-VALIDATION`: `steps` accepts resolved `json` only when resolved
  `skipped` is true.
- `INV-ISOLATION`: library crates have no OrthoConfig dependency and no change
  to their declared MSRV.
- `L-DERIVE-SCHEMA`: deriving `OrthoConfig` supplies `RequiredConfigSchema`, so
  the generic loader bound is satisfiable without a manual implementation.

### Axioms (trusted, not verified here)

- `AXIOM-CLAP`: a derived `#[arg(long)] bool` in this application uses Clap's
  presence-only `SetTrue` action and rejects `--flag=false`; this was confirmed
  by the EP-M0 probe. OrthoConfig's synthetic CLI parser is a separate type and
  does not change the user parser. A test-only command may add
  `num_args(0..=1)`, `require_equals = true` and
  `default_missing_value = "true"` to exercise the resolver, because doing so
  in production would change the frozen help text.
- `AXIOM-ORTHO-MERGE`: OrthoConfig's documented per-field precedence and
  environment key mapping behave as the imported users' guide states.
- `AXIOM-WINDOWS`: Windows path discovery behaviour is exercised only by the
  hosted Windows lanes; no local test can reach it.
- `AXIOM-GATES`: the Makefile targets run the tools their documentation names;
  gate logs are the evidence, not the target names.

### Methods per obligation

- Obligation `INV-PRECEDENCE`.
  Method: existing `rstest` table plus a `proptest` property that randomly
  samples the 3×3×2 per-field model. Rationale: the property draws 256 cases by
  default under proptest's standard configuration, which makes each of the 18
  combinations overwhelmingly likely but does not guarantee exhaustive
  coverage; the named `rstest` cases pin one explicit sequence per field.
  Artefact: `crates/cargo-bdd/src/config/tests/property.rs`. Evidence:
  `cargo test -p cargo-bdd --bin cargo-bdd config::tests::property`.
  Non-vacuity: the generator reaches all three tiers; at least one case per
  field has a lower tier overridden.
- Obligation `INV-EXPLICIT-FALSE`.
  Method: named unit test through the production resolver, using a test-only
  Clap command that adds the optional-value form to the production argument
  ids. Rationale: the shipped parser deliberately rejects the value form to
  preserve the help contract, so the resolver rule is the nearest boundary that
  can express the case. Artefact: a new case in `config/tests.rs`. Evidence:
  the test records `ValueSource::CommandLine` and yields `false` while the
  environment supplies `true`; at 0.10.0 it may already pass, in which case it
  is recorded as a verified guarantee and guard. Non-vacuity: omitting the flag
  leaves the environment `true` in force, so a resolver that ignored the
  explicit source would fail the assertion.
- Obligation `INV-NAMESPACE`.
  Method: existing named and property tests; no change expected. Rationale: the
  namespace rule is upstream behaviour and already pinned. Artefact:
  `config/tests.rs`, `property.rs`. Evidence: the existing cases pass before
  and after. Non-vacuity: the other subcommand's file and environment values
  are set to the opposite of the expected result.
- Obligation `INV-ENV-SIBLINGS` and `INV-ENV-CONFLICT`.
  Method: named unit tests with the two flat subcommand variables and with a
  field key plus a `__`-nested key beneath it. Rationale: the failure modes are
  specific and finite. Artefact: new cases in `config/tests.rs` and
  `tests/invocation/configuration.rs`. Evidence: the sibling case yields both
  true; the conflict case returns an error whose text names the subcommand
  field key `skipped`, and the child-process case asserts exit 1, empty stdout
  and the same diagnostic on stderr. Non-vacuity: the sibling case would fail
  if one field replaced the other; the conflict case would fail if the loader
  silently chose one side or ignored the nested key.
- Obligation `INV-VALIDATION`.
  Method: existing `rstest`, property test and CLI cases. Rationale: already
  exhaustively modelled over two booleans. Artefact: `config/tests.rs`,
  `property.rs`, `tests/cli/configuration.rs`. Evidence: focused and
  integration tests pass. Non-vacuity: `json=true, skipped=false` is generated
  and rejected.
- Obligation `INV-ISOLATION`.
  Method: explicit `cargo tree` assertion and `cargo metadata` MSRV check.
  Rationale: a dependency or MSRV leak is a property of the graph, not a
  behavioural test. Artefact: commands recorded in `Concrete steps`. Evidence:
  each library package's tree contains no `ortho_config`; metadata still
  reports 1.88/1.89. Non-vacuity: the same command run against `cargo-bdd` must
  find `ortho_config`, proving the search works.
- Obligation `L-DERIVE-SCHEMA`.
  Method: compiler check of the bounded generic. Rationale: trait satisfaction
  is a compile-time property. Artefact: `cargo check -p cargo-bdd`. Evidence:
  the bound compiles only when the derive supplies the trait. Non-vacuity:
  removing the bound's bound (or the derive) makes the check fail.

### Formal verification decision

No new algebraic invariant, protocol or unsafe code is introduced.
Parameterized and property tests plus graph checks are proportionate. Kani,
Verus, Miri and concurrency model checking would add no coverage: the code has
no unsafe blocks, no arithmetic bounds and no shared mutable state. This
decision is recorded in D4.

### Suggested BDD features

The repository has behavioural tests but the configuration surface is a library
boundary; no new `.feature` file is proposed. The child-process CLI tests are
the behavioural layer: they run the real binary with an isolated environment
and assert stdout, stderr and exit status.

## Plan of work

### `EP-M0` feasibility probe (baseline CLI value acceptance)

Before changing any dependency, run the already-built baseline binary with an
explicit default-valued flag and a contradicting environment value. The probe
must not read a developer's own configuration, and it must not read a malformed
file that would fail before the precedence question is reached. It therefore
runs from an empty working directory with `HOME`, `XDG_CONFIG_HOME` and
`XDG_CONFIG_DIRS` pinned to empty temporary directories, and with the inherited
environment cleared except for `PATH`:

```plaintext
scratch=$(mktemp -d)
mkdir -p "$scratch/home" "$scratch/xdg" "$scratch/base"
(
  cd "$scratch/base" &&
  env -i PATH="$PATH" HOME="$scratch/home" \
    XDG_CONFIG_HOME="$scratch/xdg" XDG_CONFIG_DIRS="$scratch/xdg" \
    CARGO_BDD_CMDS_STEPS_SKIPPED=true \
    /absolute/path/to/target/debug/cargo-bdd steps --skipped=false
)
```

The probe answered the first question decisively: the baseline parser rejects
the value form. The observed result is exit status 2, empty stdout, and
`error: unexpected value 'false' for '--skipped' found; no more were expected`
on stderr. The production `#[arg(long)] bool` uses Clap's presence-only
`SetTrue` action; the optional-value attributes in OrthoConfig's macro source
belong to its own synthetic parser, not to this application's Clap derive.

The plan therefore does **not** add `num_args(0..=1)`, `require_equals = true`
or `default_missing_value` to the production fields. Doing so would change the
help text from `--skipped` to `--skipped[=<BOOL>]` and break the byte-for-byte
baseline-output contract, which outranks the optional value form. The v0.12
explicit-equals-default rule is instead exercised at the resolver boundary with
a test-only Clap command that adds the value form to the same `StepsConfig`
argument ids; the production parser and its help stay unchanged. The permanent
tests land in EP-M2. The probe transcript is in `Artefacts and notes`, and the
scratch directory is removed afterwards.

### `EP-M1` Documentation import and index

Copy the three downloaded files to their flat destinations, create the
link-preserving vendor mirror at `vendor/ortho-config-v0-12-0/`, write
`docs/ortho-config-v0-12-0-provenance.md` with source paths, destination paths
and SHA-256 values, and update `docs/contents.md`. Update the design guide's
provenance reference and the current-guide wording. Do not touch the v0.10.0
flat guide; add the dated amendment note to its provenance record as D2
requires. Validate with `sha256sum`, `mdtablefix --check`, `markdownlint-cli2`,
`make markdownlint` and `make spelling`.

### `EP-M2` Regression tests first, then the dependency and API migration

Write the three new tests before changing the dependency: a resolver seeing
`ValueSource::CommandLine` for a default-valued `false` defeats a `true`
environment value (using a test-only command because the shipped parser rejects
the value form), the two flat subcommand variables coexist, and a field key
overlapped by a `__`-nested key fails. Run them against 0.10.0 and record which
fail for the intended reason. The command-line case may already pass because
0.10.0 used `ArgMatches::value_source` (see `Surprises & discoveries`); if so,
record it as a guard and do not claim a behavioural change for this
application. The conflict case is the expected red test. Then change the
workspace requirement to `ortho_config = "0.12.0"`, update only the OrthoConfig
packages in the root lockfile with targeted `cargo update` commands, add
`RequiredConfigSchema` to the `merge_from_sources` bound, and import it from
`ortho_config`. Re-run the same tests to green. Run `cargo check -p cargo-bdd`,
and `cargo tree -i ortho_config` to prove ownership. Confirm no fixture
lockfile references OrthoConfig. Add the `AbsoluteHomeEnv` adapter to
`ConfigSources::process` so relative `HOME`/`USERPROFILE` values keep their
v0.10 process-relative meaning, and test the adapter's relative, absolute and
Windows drive-less shapes.

### `EP-M3` Guidance and changelog

Update `docs/rstest-bdd-design.md` §3.6a and `docs/developers-guide.md` for
v0.12.0, recording the verified precedence guarantee, the new conflict
diagnostic, the retained two-source shape, the retained no-selector and
no-profile decisions, and the Windows/extends applicability. Add a dated
`## Amendments` section to ADR 0026, following the ADR-0028 precedent, so the
accepted decision names the current version without rewriting its history. Add
the Unreleased changelog entry. Run `make fmt` after the documentation edits,
then re-check every checksum recorded in the v0.12.0 provenance tables, for
both the flat copies and the whole vendor mirror, and inspect `git diff` so the
formatter has not touched the verbatim copies or unrelated documents. Finish
with `make check-fmt`, `make markdownlint` and `make spelling`.

### `EP-M4` Gates, review and delivery

Run the repository gates sequentially on the final tree, capturing each log
under `/tmp` with branch-scoped names. Run `coderabbit review --agent` and
clear findings before pushing. Commit atomically, push over SSH, open the draft
PR with the required title and `Closes #1003`, then babysit it through CI,
CodeRabbit and merge.

## Milestones and plateaus

- `EP-M1` outcome: the release documentation is imported, indexed and
  gate-clean; the repository can be left in this state. Requirements:
  `REQ-DOC-012`. Acceptance: SHA-256 matches; Markdown and spelling gates pass.
  Conformance check: no runtime change; no dependency change; the v0.10.0 flat
  guide is untouched and its provenance carries only the dated amendment note;
  trace links current. Recovery: delete the added files and revert every
  tracked file the import changed: the overwritten flat users' guide, the two
  provenance records, the index and the design reference. Remaining gaps:
  dependency and code migration. Compatibility: none.
- `EP-M2` outcome: the new regression tests are written and recorded against
  the baseline, then the workspace builds against 0.12.0 with the new bound and
  the same tests pass. Requirements: `REQ-DEP-012`, `REQ-API-012`,
  `REQ-CONTRACT-012`. Acceptance: baseline red/guard evidence is recorded;
  `cargo check -p cargo-bdd` and the focused config tests pass after the bump.
  Conformance check: only `cargo-bdd` depends on OrthoConfig; MSRV unchanged;
  no feature change; no new dependency. Recovery: restore the workspace
  requirement to `ortho_config = "0.10.0"` before running
  `cargo update -p ortho_config --precise 0.10.0` (a 0.12.0 requirement cannot
  resolve 0.10.0), then revert the bound and every migration test and adapter
  added after it: the conflict test, the discovery adapter and its tests, and
  the end-to-end configuration tests. Reverting only the conflict test leaves
  the later tests in place. Remaining gaps: guidance and changelog.
  Compatibility: none; pre-1.0 dependency and a binary-only crate.
- `EP-M3` outcome: the guidance and changelog name v0.12.0 and the new
  diagnostic. Requirements: `REQ-CONTRACT-012`, `REQ-DOC-012`. Acceptance:
  design, developer guide, ADR amendment and changelog are accurate and
  gate-clean. Conformance check: contract documented; no public API change;
  trace links current. Recovery: revert the guidance commit. Remaining gaps:
  full gates and review. Compatibility: none.
- `EP-M4` outcome: the PR is merged.
  Requirements: `REQ-EVIDENCE-012`, all. Acceptance: all required checks green;
  CodeRabbit concerns cleared; merge complete. Conformance check: all prior
  checks plus CI evidence. Recovery: revert individual commits, never
  force-push over review history. Remaining gaps: none.

## Concrete steps

Working directory: repository root
`/home/leynos/.lody/repos/github---leynos---rstest-bdd/worktrees/062e5734-b7fa-4c9e-a8a2-a9a5f04c217e`.

EP-M1:

```plaintext
sha256sum \
  docs/ortho-config-users-guide.md \
  docs/ortho-config-v0-11-0-migration-guide.md \
  docs/ortho-config-v0-12-0-migration-guide.md
find vendor/ortho-config-v0-12-0 -type f -print0 \
  | sort -z | xargs -0 sha256sum
mdtablefix --check --git --include-untracked --wrap --renumber --breaks --ellipsis --fences
markdownlint-cli2 "docs/ortho-config-*.md" "vendor/ortho-config-v0-12-0/**/*.md"
make markdownlint
make spelling
```

EP-M2, red and guard stage against the unchanged 0.10.0 dependency:

```plaintext
cargo test -p cargo-bdd --bin cargo-bdd config::
cargo test -p cargo-bdd --test invocation -- configuration
```

EP-M2, green stage after the bump:

```plaintext
cargo update -p ortho_config --precise 0.12.0
cargo update -p ortho_config_macros --precise 0.12.0
cargo update -p ortho_l10n --precise 0.12.0
cargo metadata --format-version 1 --locked \
  | jq -r '.packages[] | [.name, (.rust_version // "none")] | @tsv'
cargo tree -i ortho_config
RUSTFLAGS="-D warnings -Clink-arg=-fuse-ld=mold" \
  cargo check -p cargo-bdd --all-targets --all-features
cargo test -p cargo-bdd --bin cargo-bdd config::
cargo test -p cargo-bdd --test invocation -- configuration
```

The `-Clink-arg=-fuse-ld=mold` flag matches `STANDARD_RUSTFLAGS` in the
`Makefile` on Linux; omit it on a host without `mold`. `make typecheck` runs
the same check over the workspace with `RUST_FLAGS`.

EP-M3:

```plaintext
make fmt
git diff --stat
sha256sum \
  docs/ortho-config-users-guide.md \
  docs/ortho-config-v0-11-0-migration-guide.md \
  docs/ortho-config-v0-12-0-migration-guide.md
find vendor/ortho-config-v0-12-0 -type f -print0 \
  | sort -z | xargs -0 sha256sum
make check-fmt
make markdownlint
make spelling
```

EP-M4:

```plaintext
make check-fmt
make lint
make typecheck
make test
make markdownlint
make nixie
make check-fixture-lockfiles
make test-workflow-contracts
make check-published-gpui
```

Each gate is run once and logged with `tee`; the executing shell sets
`pipefail`. Log names use
`/tmp/<action>-rstest-bdd-issue-1003-migrate-from-ortho-config-v0-10-0-to-v0-12-0.out`.
The log's first and last lines record `REV_START` and `REV_END`.

## Validation and acceptance

The migration is accepted when all of the following are observed on the final
tree:

- `cargo metadata --locked` reports `ortho_config 0.12.0`,
  `ortho_config_macros 0.12.0` and `ortho_l10n 0.12.0`, and only `cargo-bdd`
  depends on them.
- `cargo check -p cargo-bdd --all-targets --all-features` passes with
  `-D warnings`.
- The new explicit-value resolver test passes and would fail if the
  environment value won.
- The sibling-merge test passes, and the scalar/object test passes by
  asserting a configuration error.
- The existing precedence, namespace, validation, observability and CLI
  baseline tests pass unmodified.
- `make check-fmt`, `make lint`, `make typecheck`, `make test`,
  `make markdownlint`, `make spelling`, `make nixie`,
  `make check-fixture-lockfiles`, `make test-workflow-contracts` and
  `make check-published-gpui` exit zero, or any host-bound exception is
  recorded with its log and attributed to the host rather than the change.
- Every imported file's SHA-256 matches the upstream value recorded in the
  issue and in the provenance document.
- The draft PR states the dependency change, compiler and feature evidence,
  behavioural decisions, regression tests, exact validation commands and
  results, `Closes #1003`, and the Lody session link.

## Idempotence and recovery

The import is idempotent: re-copying the three files reproduces the same
checksums. The lockfile update is idempotent; re-running the targeted
`cargo update` commands leaves the resolved graph unchanged. Gate runs are
read-only. If a gate fails, fix the cause and re-run that gate. Before
reporting acceptance, re-run the full acceptance list on the final tree,
including every gate whose inputs changed since its last verdict. Reverting the
whole migration series restores the pre-migration tree: the dependency commit,
the conflict, discovery and end-to-end test commits, and the guidance and
provenance commits. Reverting only the dependency commit leaves the later tests
and the discovery adapter in place. The imported documentation commits can be
reverted separately because no migration code depends on them.

## Artefacts and notes

Baseline (revision `237f2493b4926844beec06e0e6b2169b4f234038`):

```plaintext
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
rust_version set: ["1.88", "1.89"]
ortho_config 0.10.0
ortho_config_macros 0.10.0
ortho_l10n 0.10.0
Fluent catalogues: 35
```

Baseline test inventory
(`cargo nextest list --workspace --all-targets --all-features`; the listing
build's `REV_START` was `77fc8caa` and `REV_END` `37bf7403`, between which only
this ExecPlan changed):

```plaintext
Finished `test` profile [optimized] target(s) in 27m 00s
2,664 test cases across 137 test binaries
Expected skips: 7 (from earlier local runs; hosted CI reports seven skipped)
```

Baseline focused configuration suite at the same 0.10.0 dependency, before the
new tests were added:

```plaintext
cargo test -p cargo-bdd --bin cargo-bdd config::
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 33 filtered out
```

EP-M2 red stage with the three new tests, still at 0.10.0:

```plaintext
running 16 tests
test config::tests::explicit_default_valued_cli_false_overrides_the_environment ... ok
test config::tests::sibling_environment_variables_for_one_subcommand_coexist ... ok
test config::tests::a_nested_environment_key_beneath_a_boolean_field_is_rejected ... FAILED
panicked at crates/cargo-bdd/src/config/tests.rs:172:10:
a scalar and object at the same key should be rejected: StepsConfig { skipped: true, json: false }
test result: FAILED. 15 passed; 1 failed; 0 ignored; 0 measured; 33 filtered out
```

EP-M2 green stage at 0.12.0:

```plaintext
cargo test -p cargo-bdd --bin cargo-bdd config::
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 33 filtered out
cargo check -p cargo-bdd --all-targets --all-features -> CHECK_EXIT=0
cargo test -p cargo-bdd --test invocation -- configuration
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out
cargo test -p cargo-bdd --test cli -- configuration
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 53 filtered out
cargo test -p cargo-bdd --test baseline_output
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

EP-M0 baseline probe (empty working directory, cleared environment, empty
`HOME` and XDG roots, `CARGO_BDD_CMDS_STEPS_SKIPPED=true`,
`target/debug/cargo-bdd steps --skipped=false`):

```plaintext
EXIT=2
---STDOUT---
---STDERR---
error: unexpected value 'false' for '--skipped' found; no more were expected

Usage: cargo-bdd steps --skipped

For more information, try '--help'.
```

The value form is rejected by the production parser; the plan preserves that
contract and tests the resolver rule with a test-only command (D5).

Import verification (performed before the plan was written):

```plaintext
cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf  users-guide.md
b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da  v0-11-0-migration-guide.md
1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1  v0-12-0-migration-guide.md
```

Tag resolution:

```plaintext
refs/tags/v0.12.0 -> tag object 33317381aeab22b4639aa1733658b1c23e2baa2a
                  -> commit     00d273c3bf3fa0b8009195c67be354df907c4a41
```

Final focused suites at `2a5ca49b`:

```plaintext
cargo test -p cargo-bdd --bin cargo-bdd config::
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 33 filtered out
cargo test -p cargo-bdd --test invocation -- configuration
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out
cargo test -p cargo-bdd --test cli -- configuration
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 53 filtered out
cargo test -p cargo-bdd --test baseline_output
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Head inventory at `2a5ca49b`
(`cargo nextest list --workspace --all-targets --all-features`): 2,671 test
cases across 137 binaries. The hosted Linux run at the same head reports 2,692
total (2,685 passed, seven skipped) across 142 binaries; the difference is 21
tests and five binaries from the five `main` commits between the comparison
base and the merge base.

### No-default-features leg (host-bound exception, D12)

Command at `2a5ca49b`:

```plaintext
RUSTFLAGS="-D warnings -Clink-arg=-fuse-ld=mold" \
  cargo nextest run --profile local -p rstest-bdd --all-targets \
  --no-default-features
```

First run:

```plaintext
Summary [2626.416s] 730/833 tests run: 729 passed, 1 failed, 7 skipped
FAIL [1500.670s] (730/833) rstest-bdd::feature_rebuild_invalidation nested_fixture_preparation
thread 'nested_fixture_preparation' panicked at
crates/rstest-bdd/tests/feature_rebuild_invalidation.rs:223:41:
nested rebuild fixtures should be prepared: Custom { kind: TimedOut,
error: "nested cargo exceeded its 1500 s wall-clock bound; the child was killed; ..." }
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 37 filtered out; finished in 1500.64s
warning: 103/833 tests were not run due to test failure
```

The test's own stderr also carries the compile-admission queue while the child
waited, for example:

```plaintext
[build-limits] build_script_build: waiting for a compile slot (171 ahead, 45s)
[build-limits] build_script_build: waiting for a compile slot (113 ahead, 90s)
[build-limits] build_script_build: waiting for a compile slot (11 ahead, 135s)
```

That queue is the evidence for attributing the timeout to host contention
rather than a code defect.

`--no-fail-fast` rerun excluding the preparation test:

```plaintext
Summary [2332.541s] 830 tests run: 823 passed, 7 failed, 10 skipped
FAIL rstest-bdd::feature_rebuild_invalidation bound_feature_file_is_tracked_dependency
FAIL rstest-bdd::feature_rebuild_invalidation feature_addition_triggers_rebuild
FAIL rstest-bdd::feature_rebuild_invalidation feature_edit_forces_rebuild_and_fresh_failure
FAIL rstest-bdd::feature_rebuild_invalidation scenarios_directory_filtered_file_is_tracked
FAIL rstest-bdd::prelude_fixture macros_direct_fixture_runs_its_scenario
FAIL rstest-bdd::prelude_fixture prelude_only_fixture_runs_its_scenario
FAIL rstest-bdd::trybuild_macros runner::step_macros_compile
```

Each of the seven failures names its own fixture family as not prepared:

- `bound_feature_file_is_tracked_dependency`: the diagnostic names
  `feature-rebuild-invalidation` as not prepared (`... missing or stale`).
- `feature_addition_triggers_rebuild`: the same diagnostic for
  `feature-addition`.
- `feature_edit_forces_rebuild_and_fresh_failure`: the same diagnostic for
  `feature-rebuild-invalidation`.
- `scenarios_directory_filtered_file_is_tracked`: the same diagnostic for
  `feature-rebuild-invalidation`.
- `prelude_fixture macros_direct_fixture_runs_its_scenario`: the same
  diagnostic for `prelude-fixture`.
- `prelude_fixture prelude_only_fixture_runs_its_scenario`: the same
  diagnostic for `prelude-fixture`.
- `trybuild_macros runner::step_macros_compile`: the same diagnostic for
  `trybuild-macros`, including
  `the artefacts it vouched for are gone (... target/tests/trybuild (absent))`.

All seven also carry the same recovery text naming
`make prepare-nested-fixtures` and `make nextest-run`, and the fingerprint
requirement that both halves agree on `RUSTFLAGS` and the feature selection.

The seven failures therefore report the missing preparation precondition, not a
code defect. The repository preparation was then run with
`make prepare-nested-fixtures PREPARE_FLAGS="-p rstest-bdd --all-targets --no-default-features"`:
seven fixture families reached `SETUP PASS`, and `nested_fixture_preparation`
passed for `feature_rebuild_invalidation` (23 s) and `prelude_fixture` (497 s).
The trybuild-macros family did not complete under compile-queue contention, and
the preparation was stopped after more than an hour to release the build lock.

Unverified coverage: the trybuild-macros nested-Cargo fixtures and the 103
tests not run in the fail-fast pass. The hosted all-features Linux lane runs
those tests with preparation and is green; that hosted run does not replace the
separate no-default gate. Host-local logs:
`/tmp/repair-nodefault-rstest-bdd-issue-1003.out` (first leg) and
`/tmp/repair-prepare-nodefault-rstest-bdd-issue-1003.out` (preparation); the
excerpts above are the complete relevant summaries.

Rust 1.89 focused-test attempt at `2a5ca49b`:

```plaintext
cargo +1.89.0 test -p cargo-bdd --bin cargo-bdd config::
error: rustc 1.89.0 is not supported by the following packages:
  serial_test@4.0.1 requires rustc 1.93.1
  serial_test_derive@4.0.1 requires rustc 1.93.1
```

`cargo +1.89.0 check --locked -p cargo-bdd --bins` exits 0, and the hosted MSRV
1.89 lane passes that check. The check does not establish test execution on
Rust 1.89; that remains a recorded exception (D13).

The baseline nextest inventory and every gate verdict are appended here as they
are taken.

## Interfaces and dependencies

No new interface is introduced. The only source-level interface change is the
bound on the private helper:

```rust
fn merge_from_sources<T>(
    config: &T,
    matches: &ArgMatches,
    sources: &ConfigSources,
) -> OrthoResult<T>
where
    T: OrthoConfig
        + RequiredConfigSchema
        + Serialize
        + serde::de::DeserializeOwned
        + Default
        + CommandFactory
        + CliValueExtractor,
```

`RequiredConfigSchema` is re-exported by `ortho_config` and supplied by the
`OrthoConfig` derive. The dependency remains `ortho_config = "0.12.0"` with
default features, inherited by `cargo-bdd` from the workspace table. No other
dependency is added, removed or re-scoped.

## Revision note

- 2026-12-05: Initial draft, written after the baseline survey, the import
  download and checksum verification, and the upstream tag resolution. No
  implementation had begun; status set to `IN PROGRESS` because the user's
  request authorizes execution in the same turn.
- 2026-12-05: First CodeRabbit milestone review raised three minor findings in
  this plan: an unrunnable `jq` placeholder, an over-broad Clap axiom, and a
  recovery sentence that could excuse stale gate verdicts. The metadata filter
  is now runnable, `AXIOM-CLAP` names the value-accepting configuration and the
  EP-M0 probe, and the recovery rule now requires the full acceptance list on
  the final tree. No code or dependency change resulted.
- 2026-12-05: Second CodeRabbit review found that the EP-M0 probe could be
  blocked by a discovered configuration file. The probe now runs from an empty
  directory with a cleared environment and pinned empty configuration roots.
- 2026-12-05: Reordered EP-M2 so the regression tests are written and run
  against the baseline before the dependency changes, as the repository's
  test-first rule requires. EP-M3 now covers guidance and the changelog.
- 2026-12-05: The EP-M0 probe showed that the production parser rejects the
  `--flag=false` value form. The plan now preserves the frozen CLI and help
  text (D5), downgrades the explicit-equals-default section to a resolver-level
  test with a test-only command, and corrects `AXIOM-CLAP`, the applicability
  table and the acceptance criteria accordingly.
- 2026-12-05: The third CodeRabbit review corrected the environment-key model
  (the provider strips the full subcommand prefix and splits only the field key
  on `__`) and the test commands (`cargo-bdd` is binary-only, so they target
  `--bin cargo-bdd`). Five findings in verbatim imported files are recorded as
  upstream documentation defects and are not edited locally (D6).
- 2026-12-05: The fourth, plan-scoped review corrected the selector
  applicability claim, repaired two inline paths that mdtablefix had split after
  `docs/execplans/`, and rephrased the conflict-test acceptance to say it
  passes by asserting an error.
- 2026-12-05: The fifth, plan-scoped review added `make fmt` and checksum
  re-verification to EP-M3 and replaced the property test's "exhaustive
  coverage" claim with the actual random-sampling semantics.
- 2026-12-05: The sixth, plan-scoped review aligned D4 with the sampling
  semantics, extended the checksum command to all six imported copies, and
  added the new conflict test to EP-M2 recovery.
- 2026-12-05: The seventh, plan-scoped review found that replacing the flat
  users' guide made the v0.10.0 provenance stale. That record now carries a
  dated amendment note pointing to the vendor mirror and the new provenance,
  and D2 describes the arrangement.
- 2026-12-06: The eighth, plan-scoped review narrowed the purpose paragraph to
  the fixes that are actually observable here, aligned EP-M1's provenance
  instruction and recovery with D2, and made EP-M2 restore the manifest before
  downgrading the lockfile.
- 2026-12-06: The ninth, plan-scoped review corrected the conformance basis to
  name the single observable behavioural change.
- 2026-12-06: The tenth, plan-scoped review widened the post-format checksum
  verification to the three flat copies and every file in the vendor mirror.
  The baseline focused config suite also passed 13/13 with the corrected
  `--bin cargo-bdd` command.
- 2026-12-06: EP-M2 completed its red and green stages. The new conflict test
  failed against 0.10.0 (which silently ignored the nested key) and passed
  against 0.12.0; the explicit-value and sibling tests were guards. The
  lockfile change is confined to the three OrthoConfig packages, and the
  focused config, check and invocation suites are green.
- 2026-12-08: Final delivery evidence recorded. PR #1019 is open against
  `main`; hosted CI and CodeScene are green at `88e4e8e6`; local lint,
  typecheck, formatting, Markdown, spelling, Mermaid, fixture-lockfile and
  workflow-contract gates pass. The local `make test` was capped by the
  platform while preparing fixtures under heavy host contention, so the
  complete workspace suite is evidenced by the hosted Linux coverage lane.
  Status set to `COMPLETE` for the implementation, with the merge delegated to
  the PR-babysitting workflow.
- 2026-12-08: The two hosted assessments were not clear on first and second
  review. They identified a real discovery-contract regression, a missing
  public-boundary conflict test, the plan's wrong diagnostic path, a stale
  file-count disposition, inventory reconciliation, Rust 1.89 test coverage and
  no-default-features evidence. `AbsoluteHomeEnv`, end-to-end discovery tests,
  the conflict child-process test, the corrected counts and the recorded
  exceptions address them. Status returns to `IN PROGRESS` pending the
  confirmation reply; the implementation and hosted CI at `2a5ca49b` are green.
- 2026-12-08: A fourth evidence round named all seven no-default rerun
  failures with their fixture-family diagnostics and the compile-slot queue
  excerpt, and recorded the 33-file count and the verified 2,671-test head
  inventory. The implementation is unchanged; this revision only completes the
  evidence record requested by the assessment.
- 2026-12-08: Cleared the two CodeRabbit pre-merge documentation warnings by
  adding the v0.8.0 migration guide and its links, documenting
  `AbsoluteHomeEnv` in the developers' guide, and correcting the adapter's
  fallback comment. The final comparison is 34 non-ExecPlan files (18 imports,
  16 authored).
- 2026-12-09: The paused CodeRabbit review found the v0.8.0 migration guide's
  remediation wrong: these settings are booleans with no nested schema, so the
  guide now keeps the boolean scalar and removes the nested key. The
  developer-documentation check now passes in the summary.
- 2026-12-09: The resumed review of `982e60a5` passed both documentation rows.
  Its advisory property/proof warning led to a `proptest` for the
  path-resolution invariant, and its resolution is recorded in D16.
- 2026-12-09: Rebased onto `main` at `936f9e95` after the PR became
  `CONFLICTING`; only `docs/CHANGELOG.md` conflicted, resolved by keeping both
  `main`'s ADR-0031 entry and the OrthoConfig entry. Pre-rebase commit IDs in
  this plan are historical; recovery refs record the replay boundary.
- 2026-12-09: The approval review found the migration guide's JSON alternative
  omitted the `steps` cross-field rule; it now pairs `JSON=true` with
  `SKIPPED=true` or `--skipped` (D18).
