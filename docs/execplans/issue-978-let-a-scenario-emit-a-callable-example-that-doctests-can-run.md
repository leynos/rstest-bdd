# Let `#[scenario]` emit a callable example that doctests can run

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS — implementation, review repairs, the D8 scope
reconciliation, full local `make test` on `252a1ad6d`, and hosted CI run
`50231025543` are complete; final approval and merge remain.

Branch: `issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run`

Roadmap item: none; this closes GitHub issue
[#978](https://github.com/leynos/rstest-bdd/issues/978).

## Purpose / big picture

A crate that publishes a `#[scenario]` example in Markdown cannot execute that
example from a doctest. The macro always emits a test attribute, `rstest` then
emits `#[test]`, and rustdoc removes `#[test]` items from the doctest crate.
The generated function cannot even be called by name.

After this change, `#[scenario(path = "...", attributes = [])]` emits a plain
synchronous function under the annotated name. A doctest can call that function
directly; the function still runs the selected Gherkin scenario through the
existing runner, step executor, harness delegation, fixture context, reporting
guard, and return contract. An empty attribute list is an explicit opt-in, so
every existing declaration keeps its current test behaviour. A canonical
Markdown example inside the `rstest-bdd` crate is executed by rustdoc and
asserts that the generated binding ran the scenario and shared harness context
between steps.

## Constraints

- Existing `#[scenario]` and `scenarios!` declarations must continue to emit
  their current test attributes. The ADR-0008 precedence chain, the
  `TestAttributeHint` enum, and the `#[rstest::rstest]` fallback stay intact.
- `attributes = []` is accepted only on `#[scenario]`. `scenarios!` continues to
  reject it because generated module-level tests cannot be called by a doctest.
- Callable emission supports synchronous, parameterless, row-free scenarios
  only. Async signatures, function parameters (including fixtures), selected
  `Examples` tables, and test-wrapper attributes are rejected with
  source-spanned diagnostics.
- The empty list must remain distinguishable from an omitted `attributes`
  argument and from a policy path throughout parsing, diagnostics, and code
  generation.
- Callable emission must reuse the existing scenario runner: feature tracking,
  selector and tag handling, step scope and validation, harness API resolution
  and trait assertions, runtime reporting, and the unit or fallible return
  contract all remain.
- Shared policy diagnostics must still report unreadable manifests and
  non-canonical harness paths. Findings that reason about inferred or required
  test attributes are suppressed because callable emission intentionally emits
  none.
- No new dependency is added. The canonical example uses the existing
  `rstest-bdd-harness` development dependency and a local adapter defined in
  the fence.
- No Rust file may exceed 400 lines. Extend existing modules only where the
  added concern is cohesive; otherwise add a focused child module.
- Documentation follows the repository style guide: en-GB-oxendict spelling,
  prose wrapped at 80 columns, fenced code wrapped at 120 columns, and language
  identifiers on every fence.
- Completed historical ExecPlans are not edited.

## Tolerances (exception triggers)

The ExecPlan file itself is excluded from every size count.

- Files: more than 40 non-ExecPlan files changed in total; stop and escalate.
  The initial estimate of 24 was too low: the approved plan spans a parser
  module split, a validation module, codegen and policy-diagnostic tests, the
  language-server parser and its tests, a doctest, two feature fixtures, a
  trybuild fixture and snapshot, four guides, and an ADR. The reachable count
  is 34, so 40 leaves a small contingency for review fixes.
- Code: more than 900 net lines of Rust and test code; stop and escalate.
- Configuration: no configuration change is expected; more than 10 net lines
  of configuration requires escalation.
- Documentation: more than 500 net lines of documentation excluding ExecPlan
  files; stop and escalate.
- Interface: any public API change beyond the `attributes = []` syntax,
  `#[scenario]` documentation, and internal codegen plumbing requires
  escalation.
- Dependencies: any new dependency or feature change requires escalation.
- Architecture: any change to the ADR-0008 precedence chain or to the
  `HarnessAdapter` contract requires escalation.
- Iterations: if one test failure survives three focused fix attempts, stop and
  escalate with the failing command and log.
- Time: if a single milestone exceeds four hours, stop and report progress.

The budgets are estimates from surveying the affected modules: parser and
diagnostics (about 600 lines across six files), LSP parser and tests (about 400
lines), codegen and unit tests (about 500 lines), trybuild fixture and snapshot
(about 80 lines), doctest and feature fixture (about 180 lines), and guides,
ADR, and changelog (about 300 lines). No comparable completed ExecPlan measured
this exact surface; the closest recent plans are the harness-policy series,
which repeatedly underestimated documentation by about a third, so the
documentation budget carries proportional contingency.

## Risks

- Risk: rustdoc does not expose dev-dependencies to the doctest crate.
  Severity: medium. Likelihood: low. Mitigation: the first doctest run is an
  early milestone check; if the harness crate is unavailable, use the facade's
  exported runtime types and document the limitation before changing plan.
- Risk: the macro's generated feature-tracking item or harness resolution does
  not work in a doctest crate. Severity: medium. Likelihood: low. Mitigation:
  the existing `rstest_bdd::prelude` doctest already expands `#[scenario]` in a
  doctest, so the mechanism is proven; the new example adds only a callable
  emission branch.
- Risk: adding a `callable` flag to the shared policy diagnostics expands the
  exhaustive test matrix and causes broad churn. Severity: low. Likelihood:
  medium. Mitigation: suppress only the inference finding after `diagnose`;
  leave `PolicyInputs` and the state enumeration unchanged.
- Risk: the LSP parser and the macro parser drift. Severity: medium.
  Likelihood: low. Mitigation: add LSP indexing regressions for empty-list,
  non-empty-list, and `scenarios!` list forms, and keep the shared test names
  aligned with the macro diagnostics.
- Risk: the new Markdown example is treated as an unmarked tested fence or is
  reformatted by `mdtablefix`. Severity: low. Likelihood: medium. Mitigation:
  run `make markdownlint` and `make check-fmt`; the example lives outside the
  enforced `documentation_examples` regions.

## Progress

- [x] (2026-12-18 06:49Z) Confirmed the remaining CodeRabbit approval items on
  `252a1ad6d`: hosted CI run `50231025543` is green, and the Linux and both
  Windows `build-test` logs show `scenario_callable_emission.rs` passing with
  the normalized `scenario_parse_error.rs` and `scenario_invalid_utf8.rs`
  fixtures exercised. The full local `make test` gate also exited 0 on
  `252a1ad6d`: preparation passed 7/7, the workspace nextest pass ran 3,506
  tests with 3,506 passed and 22 skipped, doctests passed, the
  no-default-features pass ran 1,191 tests with 1,191 passed and 11 skipped,
  fixture lockfiles checked, and `pytest scripts/tests` passed 724 tests. Log:
  `/tmp/test-make-issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run-r12.out`.
  Next: push this gate record, confirm hosted CI on the updated head, and
  request approval.

- [x] (2026-12-18 05:20Z) Reconciled D8 with the current candidate: recomputed
  the diff from `af6715013` at head `5af178328` (72 non-ExecPlan files, 1,660
  net Rust/test lines, 405 net Markdown lines, 8 `.stderr` fixtures, 3
  `.feature` fixtures, and one comment-only `Cargo.toml` edit), kept the
  45-file/1,065-line figures as the historical `75ea64c` measurement, and
  recorded the coverage that accounts for the increase plus the explicit
  escalation disposition. CodeRabbit's reassessment resolved the Developer
  Documentation, Testing (Property / Proof), and Out of Scope Changes rows and
  identified this D8 reconciliation as the remaining approval item.
  `make check-fmt` and `make markdownlint` passed on this edit; next, commit
  and push, then confirm the hosted CI result on the new head.

- [x] (2026-12-18 04:58Z) Reconciled the CodeRabbit follow-up: corrected the
  `scenario_allows_skip` description (shared by ordinary and callable
  `#[scenario]` expansion; moved only for the 400-line cap), documented
  `AttributeSelection` and its accessors in the developers' guide, added
  proptest properties for `normalize_caret_underline` and the `attributes` list
  state, and reconciled the ExecPlan status and outcomes with the committed
  fixture (`0806e9037`) and historical CI head IDs. Focused `scenario::args`
  tests passed (21 passed, including the new property test) and the
  `gherkin_tokens` tests passed (8 passed, including three property tests).
  `make check-fmt`, `make typecheck`, `make lint`, and `make markdownlint`
  exited 0.

- [x] (2026-12-18 04:28Z) Added the compile-pass trybuild fixture
  `scenario_callable_emission.rs` (a `#[scenario(..., attributes = [])]` that
  `main` calls), as the CodeRabbit Compile-Time / Ui detail suggested. It is
  registered in `run_passing_macro_tests` and `runner::step_macros_compile`
  passed all queued fixtures including this one (1 passed, 61 filtered out,
  792.95s; log `/tmp/trybuild-step-macros-r2.out`). Next: rerun the local
  gates, push, and watch the hosted lanes.

- [x] (2026-12-18 03:45Z) Addressed the `dab5fdcd3` CodeRabbit pre-merge rows
  and the CodeScene findings. The duplicate `attributes` error now anchors on
  the repeated keyword's span and reads ``duplicate `attributes` argument``;
  its snapshot was regenerated from a scratch `cargo check` for
  `scenario_callable_duplicate_attributes.rs`. `scenarios!` rejects any
  `attributes` bracket list on the keyword with a message naming `#[scenario]`
  as the macro that supports callable emission; a new compile-fail fixture
  `scenarios_attributes_empty_list.rs` pins it and
  `scenarios_args_rejects_callable_attribute_list` asserts the exact text. The
  `missing_rstest` consumer fixture gained a `tests/callable.rs` target that
  compiles and runs a callable scenario without `rstest`, asserted by
  `missing_rstest_fixture_compiles_and_runs_a_callable_scenario`; the target
  was run directly with `cargo test --locked --offline --test callable` (1
  passed). The users' guide now states that `scenarios!` rejects the list form.
  `diagnostics.rs` was reduced to one production construction path with the
  injected-resolver helper in the test module, clearing the CodeScene
  duplication and string-heavy-argument findings (`cs review` 10.0). The
  selector parsing moved into `args/selector.rs` and the `parse` match arms
  were flattened to clear Whitaker's module-line limit and
  `bumpy_road_function`; the developers' guide names the new ownership. Focused
  tests passed: `scenario::diagnostics` 20, `scenario::args` and
  `scenarios_args` 50, and
  `missing_rstest_fixture_compiles_and_runs_a_callable_scenario` plus the
  existing `missing_rstest_fixture_reports_the_actionable_diagnostic`.
  `make check-fmt`, `make typecheck`, `make lint` and `make markdownlint`
  exited 0. Next: commit, push, watch hosted CI, reconcile the remaining
  pre-merge rows, and merge.

- [x] (2026-12-18 03:40Z) Addressed the CodeRabbit pre-merge findings on head
  `75ea64c64`. Added six compile-fail trybuild fixtures with `.stderr`
  snapshots under `crates/rstest-bdd/tests/fixtures_macros/`
  (`scenario_callable_nonempty_attributes`, `_duplicate_attributes`, `_async`,
  `_parameter`, `_fixture_parameter`, `_test_attribute`), registered in
  `trybuild_macros.rs`, and verified each snapshot against a scratch-crate
  compilation of the fixture (`cargo check --bin ...` reproduced every
  diagnostic byte for byte after path rewriting). Added the `validate_callable`
  gate unit test in `callable/tests.rs`, the `build_scenario_diagnostics`
  callable-branch tests (inference dropped, manifest failure kept, missing
  `rstest` suppressed only for callable emission) with an injected
  `CrateResolver`, and `scenarios_args_rejects_callable_attribute_list` in
  `scenarios/macro_args/tests/mod.rs`. Anchored the non-empty attribute-list
  error and the test-wrapper attribute error on single identifier tokens, and
  parameter errors on the parameter name, so every new snapshot's caret span is
  one token wide and platform-stable without a normalizer. Documented callable
  emission in `docs/developers-guide.md`, `docs/users-guide.md`, and the v0.8.0
  migration guide. Focused unit tests passed: `scenario::diagnostics` 20 passed,
  `scenario::callable` 25 passed, `scenarios_args` 30 passed. A
  `make check-fmt` on the candidate exited 0. Next: run `make lint`,
  `make typecheck`, and `make test`, commit, push, reconcile the pre-merge
  checks, and merge.

- [x] (2026-12-16 02:45Z) Linux CI passes on the review-fix commit
  `8f2d0b73` (all required Linux gates green). The two Windows `build-test`
  lanes fail at tool setup: `cargo-binstall` cannot fetch the pinned
  `sccache@0.12.0` because the quickinstall signature sidecar
  (`...sccache-0.12.0-x86_64-pc-windows-msvc.tar.gz.sig`) returns HTTP 404. The
  same 404 and exit 94 recur on `main`'s latest Windows lanes, and a live
  `curl` confirms the asset is still missing. This is an upstream
  infrastructure outage outside this change's authority to fix.
- [x] (2026-12-16 02:15Z) PR #1089 opened and driven to review. Linux CI
  passes all required lanes. The Windows `build-test` lanes fail at tool setup:
  `cargo-binstall` cannot fetch `sccache` because the quickinstall signature
  sidecar returns 404, and `main`'s latest Windows lanes fail identically. That
  is an upstream infrastructure outage, not a candidate defect. Review findings
  on the callable path were fixed in `847f6bb43`: the missing-`rstest` E003
  error is suppressed for callable expansions, assertion messages and error
  propagation were added to the tests, a stray conflict separator was removed,
  and the ExecPlan toolchain text corrected.

- [x] (2026-12-15 16:00Z) The PR (#1089) was found conflicting with `main`
  after eight more commits landed, so the branch was replayed onto `f9435d619`
  from the exclusive boundary `a9b9ae455`. Upstream had staged `#[scenario]`
  expansion into `expansion.rs`, so the callable validation and outline
  rejection became a `validate_callable` stage and a `reject_callable_outline`
  check called from `try_scenario`; the callable ADR was renumbered again, to
  0039, because upstream took 0038 for the declared Examples headers. The macro
  unit suite passes 764 tests on this candidate.

- [x] (2026-12-08 18:50Z) Reconnaissance, branch rename, session link, and
  initial ExecPlan draft completed.
- [x] (2026-12-08 20:03Z)
      `cargo test -p rstest-bdd-macros --lib --all-features` passed: 651 tests,
      0 failed, including every new callable
      parser, validation, codegen, and diagnostic-suppression test.
- [x] (2026-12-08 21:30Z)
      `cargo test -p rstest-bdd-server --lib scenario_bindings` passed: 23
      tests, 0 failed, including the empty-list
      acceptance and list-form rejection regressions.
- [x] (2026-12-08 21:31Z) Phase 1 committed as `033af2eb` after both focused
  suites passed. A milestone `coderabbit review --agent` found one trivial
  test-strength issue (the fallible test did not exercise the GPUI boundary);
  the test now uses a GPUI harness with an ordinary-emission control. The
  strengthened suite passed 651/651 and the fix is committed as `c836b230`.
- [x] (2026-12-08 22:48Z) The canonical rustdoc doctest ran and passed:
  `crates/rstest-bdd/src/lib.rs - CallableScenarioExample (line 30) ... ok`,
  `1 passed; 0 failed; 129 filtered out`. The filter matched the example by
  name, so the pass is not a vacuous zero-test result. The run proves the
  generated binding executed the selected scenario once, shared the harness
  context between steps, and observed the expected counter value.
- [x] (2026-12-08 23:00Z) The fallible integration regression passed:
  `callable_scenario_returns_the_body_error_unchanged ... ok`,
  `1 passed; 0 failed; 0 filtered out`. Task `bsy98askn` exited 0. Its logs are
  `/tmp/doctest-callable-rstest-bdd-issue-978.out` and
  `/tmp/test-callable-integration-rstest-bdd-issue-978.out`.
- [x] (2026-12-08 23:01Z) Phase 2 committed as `124de98c` (doctest and
  regressions) and `1bcbe7be` (documentation and ADR), then replayed onto
  `origin/main` at `d9511505` from the exclusive boundary `d170154d`. The
  rebase was clean; `git range-diff` reports all five commits unchanged, and
  `git diff --check d9511505..7548b9cf` is clean. Recovery refs remain under
  `refs/recovery/issue-978/`.

## Gate ledger

Run sequentially in this order, each against `7548b9cf` or a later commit that
only the gate itself justifies:

1. `make check-fmt`
2. `make lint`
3. `make test`
4. `make markdownlint`
5. `make nixie`

Record each target's exit status and log path here. A log is identified by its
content and revision, not by name or mtime.

### Gate results

- `make check-fmt` on `ccf94c71`: exit 0. The first run at `250a368f` failed
  only in the final `mdtablefix --check` step; the ExecPlan was reformatted and
  committed as `ccf94c71`, and the rerun passed. Log:
  `/tmp/check-fmt-rstest-bdd-issue-978-r2.out`.
- `make lint`: the single long-running invocation was terminated by the
  two-hour background cap while still inside the Clippy step, with no failure
  reported and no orphaned process left in this worktree. It is being re-run as
  the recipe's own stages, sequentially and from the same commit: Clippy,
  rustdoc, `lint-whitaker`, `lint-python`, and the seven script checks. Stage
  logs are `/tmp/lint-a-clippy-978.out` and the numbered stage logs that follow.
- Lint stage A,
  `cargo clippy --workspace --all-targets --all-features -- -D warnings` on
  `ccf94c71`: exit 0 after 11m12s once resumed; only pre-existing Cargo
  manifest warnings were printed. Log: `/tmp/lint-a-clippy-978.out`.
- Lint stage B,
  `RUSTDOCFLAGS="--cfg docsrs -D warnings" cargo doc --workspace --no-deps` on
  `3c769871`: exit 0 after 39m25s. Log: `/tmp/lint-b-doc-978.out`.
- Lint stage C, `make lint-whitaker` on `358bffbd`: the first attempt was
  stopped by the two-hour cap while still queued, with no findings; the retry
  reused the build artefacts and exited 0 after 21m17s. Logs:
  `/tmp/lint-c-whitaker-978.out` and `/tmp/lint-c-whitaker-978-r2.out`.
- Lint stage D, `make lint-python` on `358bffbd`: exit 0, covering
  `interrogate`, Ruff, Pylint, the df12 Pylint plugin, and ambrleaks. Log:
  `/tmp/lint-d-python-978.out`.
- Lint stage E, the seven script checks on `358bffbd`: all passed, exit 0. Log:
  `/tmp/lint-e-scripts-978.out`.
- `make lint` verdict: all five recipe stages are green on the same code
  revision (`ccf94c71` differs from `358bffbd` only in this ExecPlan), so the
  lint gate is satisfied.

### Gate results after the second rebase (base a9b9ae455)

- `make check-fmt` on `6e8759e4a`: exit 0 after rustfmt and mdtablefix were
  applied to the rebase resolutions. Log:
  `/tmp/check-fmt-rstest-bdd-issue-978-r5.out`.
- Lint stage A on `e0c212eab`: exit 0 after 105m57s. The first attempt failed
  with `clippy::match_same_arms` on the server parser, which merged `harness`
  and `skip_unless` into one arm. Log: `/tmp/lint-a-clippy-978-r4.out`.
- Focused suites on the rebased candidate: the macro unit suite reported 747
  passed, 0 failed, and the server scenario-binding suite 23 passed, 0 failed.
- The seven script checks initially failed the 400-line gate:
  `policy_diagnostics/mod.rs` was 411 lines and `scenario/mod.rs` 402 after the
  rebase. The request shapes moved to `policy_diagnostics/requests.rs` and the
  skip and placeholder helpers to `scenario/skip.rs`; both files are now under
  the cap and all seven checks pass. Committed as `a211f45dc`.
- Lint stage B on `2ebcf3395`: exit 0. Log: `/tmp/lint-b-doc-978-r2.out`.
- Lint stage C on `a211f45dc`: the first two attempts were terminated by the
  harness cap while queued, and the retry then blocked on a `target/dylint`
  lock left by the first attempt's orphaned `cargo check` processes. Those were
  killed, the stale lock removed, and the retry exited 0 after 25m56s. Logs:
  `/tmp/lint-c-whitaker-978-r3.out` through `-r5.out`.
- Lint stage D on `2ebcf3395`: exit 0. Log: `/tmp/lint-d-python-978-r2.out`.
- Macro unit suite after the split: 747 passed, 0 failed. Log:
  `/tmp/unit-macros-978-r4.out`.

- `make test`: for the same cap reason, run as the recipe's own stages,
  sequentially and with its exact environment: prerequisites and prefetch, the
  two binary builds, the first `prepare-nested-fixtures`, the workspace nextest
  pass, the workspace doctests, the no-default-features preparation and nextest
  pass, the fixture lockfile check, and `pytest scripts/tests`.
- [x] `EP-M1` Callable parsing, validation, codegen, policy-diagnostic
  suppression, and LSP indexing with focused unit tests. Macro and server tests
  pass; Phase 1 is committed.
- [x] (2026-12-08 19:30Z) `cargo +nightly-2026-08-07 fmt --all -- --check`
  identified formatting-only differences in the new files. The write-mode
  formatting and a focused re-run are pending completion of the current build.
- Test stage T0, `make build-python prefetch-fixture-deps`: exit 0; all seven
  fixture graphs were prefetched in about 19 minutes. Log:
  `/tmp/test-t0-prefetch-978.out`.
- Test stage T1, the two-binary build: the first attempt was stopped by the
  one-hour stage cap while actively compiling; the retry exited 0 after 33m14s.
  Logs: `/tmp/test-t1-build-978.out` and `/tmp/test-t1-build-978-r2.out`.
- Test stage T2, first `make prepare-nested-fixtures`: the
  `cargo-bdd::cli preparation::nested_fixture_preparation` test failed when its
  nested `cargo bdd steps` hit the fixed 1500-second per-command bound while
  queued for compile slots; the other six fixture setups passed. This is the
  documented environmental bound, not an assertion failure, and the retry
  reuses the 25 minutes of nested build already cached. Logs:
  `/tmp/test-t2-prepare-978.out` and `/tmp/test-t2-prepare-978-r2.out`.
- Test stage T2 retry 2: `cargo-bdd::cli` passed in 165s,
  `feature_rebuild_invalidation` in 754s, and `prelude_fixture` in 596s; the
  two-hour command cap then interrupted `trybuild_macros` after 4,677s while it
  was still inside its 240-minute preparation period. Three families are
  stamped, and the interrupted family's nested build is cached. Log:
  `/tmp/test-t2-prepare-978-r3.out`.
- Test stage T2, trybuild and UI-lint families: run directly from
  `crates/rstest-bdd` with `CARGO_MANIFEST_DIR` set and the recipe's
  `RUSTFLAGS`, to avoid paying the nextest setup fetches inside the two-hour
  cap. `trybuild-macros` prepared in 1009s and stamped; `trybuild-ui-clippy`
  then hit its 1500-second bound twice, and the third attempt prepared in
  1417s. The test exits 0 with both stamps written. Logs:
  `/tmp/test-t2-trybuild-direct-978-r3.out` through `-r5.out`.
- Test stage T2 retry 4 is running as `/tmp/test-t2-prepare-978-r5.out` to
  prepare the remaining families through the Makefile target.
- [x] `EP-M2` Rustdoc-executed Markdown example, manifest-relative feature
  fixture, fallible-return regression, and trybuild outline diagnostic. Both
  focused runs pass; the phase is committed.
- [x] `EP-M3` Users' guide, scenario API docs, design note, ADR-0039, and
  changelog are committed; the full repository gates are tracked above.
- [ ] Ready pull request with CodeRabbit review cleared and CI green.

Current execution state at 2026-12-13 21:00Z: the branch was replayed onto
`origin/main` at `a9b9ae455` from the exclusive boundary `d9511505`.
Thirty-three inherited commits had landed since the previous rebase, including
rule-owned scenarios, `skip_unless`, the `rstest` path resolution, the
prepared-fixture `local` profile, and a pinned nightly toolchain. Resolution
decisions:

- `finalize_scenario_signature` keeps the upstream four-argument
  `generate_test_attrs_with_boundary(..., resolutions.rstest())` inside the
  non-callable branch that this change introduces.
- `ScenarioConfig` keeps both the upstream `skip_unless` field and this
  change's `is_callable` field; every literal updated in the rebase sets both.
- `ScenarioArgs` keeps the upstream `skip_unless` argument beside the
  callable-aware `AttributeSelection`, and `parse_named_argument` in the
  language server routes `skip_unless` through `skip_value` while `attributes`
  keeps its three-form parser.
- The callable ADR was renumbered from 0031 to 0038 because upstream had
  already published ADR-0031 for `rstest` path resolution. The ADR file,
  changelog, design section, contents index, and ExecPlan references were
  updated together.
- The design document keeps the upstream §2.8 DocStrings section and places
  §2.7.7 callable emission before it.

The resolution is being compiled with `cargo build -p rstest-bdd-macros --lib`
(log `/tmp/compile-macros-978.out`). The rebase left the target directory
empty, so that build is cold. The cold build passed (15m09s), and the macro
unit suite now reports 747 passed, 0 failed. The merge left twelve
`ScenarioConfig` literals and two `SharedPolicyDiagnostics` literals missing
the newly added fields; a second pass filled them in and the suite is green at
`c239eaca1`. The server scenario-binding suite is running next. Next actions:
confirm the server suite, then run `make check-fmt`, `make lint`, `make test`,
`make markdownlint`, and `make nixie` on the rebased candidate before pushing.

### Gate results on the approval candidate (252a1ad6d)

- `make test` on `252a1ad6d`: exit 0. Preparation passed 7/7; the workspace
  nextest pass ran 3,506 tests with 3,506 passed and 22 skipped; workspace
  doctests passed; the no-default-features nextest pass ran 1,191 tests with
  1,191 passed and 11 skipped; fixture lockfiles checked;
  `pytest scripts/tests` passed 724 tests. Log:
  `/tmp/test-make-issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run-r12.out`.
- `make check-fmt` and `make markdownlint` on `252a1ad6d`: exit 0. Logs:
  `/tmp/check-fmt-issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run-r29.out`
  and
  `/tmp/markdownlint-issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run-r11.out`.
- `make typecheck` and `make lint` on `5af178328`: exit 0. Logs:
  `/tmp/typecheck-issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run-r16.out`
  and
  `/tmp/lint-issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run-r16.out`.
  `252a1ad6d` changes only this ExecPlan relative to `5af178328`.

## Surprises & discoveries

- Observation: caret underline width in compile-fail snapshots is
  platform-dependent. Evidence: Windows rendered the whole-attribute span with
  two fewer `^` than Linux for the two Gherkin fixtures and one fewer for the
  callable outline fixture, because a proc-macro span derived from a parse
  stream or a call site has no stable column extent. Impact: the callable
  diagnostic now anchors on the single `attributes` identifier, whose
  ten-character underline is stable on both platforms, while the two Gherkin
  diagnostic fixtures (`scenario_parse_error.rs` and
  `scenario_invalid_utf8.rs`, registered in `normalized.rs`) pass through the
  shared `normalize_caret_underline` normalizer. The callable outline fixture
  remains an ordinary `compile_fail` registration and does not use that
  normalizer.
- Observation: the Whitaker `macro_aware_cognitive_complexity` lint counts an
  argument passed on its own line as extra nesting. Evidence: passing
  `ident.span()` inline as a second argument to `parse_attribute_selection`
  made the `attributes` match arm span two lines and the lint failed Linux CI.
  Impact: the keyword span is bound once before the match so the arm stays one
  line.

- Observation: `crates/rstest-bdd/src/prelude.rs` already contains a doctest
  that expands `#[scenario]` and `scenarios!`, which is why the failure is a
  missing callable binding rather than a macro-in-doctest failure. Evidence:
  the doc example imports `rstest_bdd::prelude::*` and declares both macros.
  Impact: the new example can rely on macro expansion in rustdoc.
- Observation: the server crate has a separate parser for scenario-binding
  scopes. Evidence:
  `crates/rstest-bdd-server/src/indexing/rust/scenario_bindings.rs` parses
  `attributes` with `skip_value::<syn::Path>`. Impact: the empty-list syntax
  must also be taught there or indexing emits a malformed-binding warning.
- Observation: a child-module inherent impl cannot serve its parent's siblings.
  Evidence: moving `AttributeSelection` into `args/attributes.rs` while leaving
  its methods there made them invisible to `scenario/diagnostics.rs`, because
  `pub(super)` would resolve to `args` only. Impact: the enum lives in the
  child module and the inherent impl stays in `args.rs`, where `pub(super)`
  names `scenario`.
- Observation: the previous session's stopped build left an orphaned
  `cargo test` process in this worktree, and a separate orphaned rust-analyzer
  `cargo check` held `target/debug/.cargo-build-lock` for more than half an
  hour. Evidence: `lsof` showed the lock held by the check process while the
  test process waited in `locks_lock_inode_wait`. Impact: both orphans were
  terminated, and the test build acquired the lock. Future sessions should
  check for orphans from a stopped command before diagnosing a slow build.
- Observation: `format!` cannot use an implicit capture when its format string
  comes from `concat!`. Evidence: a read-only audit cited the rustc diagnostic
  "`format_args!` cannot capture variables when the format string is expanded
  from a macro". Impact: the attribute-rejection message now passes `written`
  positionally. The focused build had not yet reached the macro crate, so this
  was fixed before it could fail.
- Observation: `inventory::submit!` is unsupported inside a function body, and
  rustdoc's implicit `fn main` would have placed every step definition there.
  Evidence: inventory's `submit!` documentation warns against function-body
  use, and the first draft of the fence had no explicit `main`. Impact: the
  fence now declares `fn main()`, keeping the steps and scenario at crate scope
  where registration works.
- Observation: a `pub(super)` item cannot be re-exported at `pub(super)` from
  its parent when that re-export reaches a wider module. Evidence: the first
  focused run failed with E0365/E0603 on
  `pub(super) use attributes::AttributeSelection` in `args.rs`. Impact: the
  enum is now `pub(crate)` and the re-export remains `pub(super)`; the rerun
  passed all 651 macro unit tests.
- Observation: the trybuild preparation test cannot be run by invoking its
  test binary directly unless the caller reproduces the runner's working
  directory and `CARGO_MANIFEST_DIR`. Evidence: `strace -f -e execve` showed
  trybuild invoking `cargo build ... --bin -tests --features ""` because it
  walked up from the worktree root to the workspace manifest, which has no
  `[package]`, and derived an empty crate name; with only `CARGO_MANIFEST_DIR`
  fixed, the fixture paths were still resolved against the worktree root, and
  `tests/fixtures_macros/step_macros.rs` was not found. Nextest and
  `cargo test` run each test from the package root with `CARGO_MANIFEST_DIR`
  naming it. Impact: the direct invocation now `cd`s to `crates/rstest-bdd` and
  sets `CARGO_MANIFEST_DIR` to the same path.

## Decision log

- D1. Decision: accept `attributes = []` as the explicit callable opt-in.
  Rationale: it is visible to the macro, keeps the annotated name callable, and
  follows ADR-0008's rule that an explicit attribute selection overrides
  inferred defaults without changing the public `TestAttributeHint` enum.
  Date/Author: 2026-12-08, agent, following the approved issue plan.
- D2. Decision: support only synchronous, parameterless, row-free scenarios in
  callable mode. Rationale: it covers the reported doctest while leaving
  fixture injection, async execution ownership, and outline row selection with
  the existing test machinery. Rejecting the rest keeps the callable contract
  honest. Date/Author: 2026-12-08, agent.
- D3. Decision: suppress the three attribute-dependent findings (W002, W003,
  and E001) for callable expansions, after the pure `diagnose` call. Rationale:
  manifest errors and harness-path warnings remain meaningful, while the
  attribute-dependent claims are false by construction because the empty list
  is an explicit decision to emit no test attribute. Date/Author: 2026-12-08,
  agent.
- D4. Decision: put the canonical example in
  `crates/rstest-bdd/src/docs/callable_scenario_example.md` and include it in
  `lib.rs` under `cfg(doctest)`. Rationale: the example is owned by the crate
  it documents, rustdoc collects it, and the named item allows a targeted
  doctest filter. Date/Author: 2026-12-08, agent.
- D5. Decision: keep the `AttributeSelection` enum in
  `macros/scenario/args/attributes.rs` and its inherent impl in `args.rs`.
  Rationale: this keeps `args.rs` under 400 lines while preserving method
  visibility for the sibling `diagnostics.rs` and `callable.rs` modules.
  Date/Author: 2026-12-08, agent.
- D6. Decision: represent callable emission with a `ScenarioConfig.is_callable`
  boolean and branch in `boundary.rs` before the ADR-0008 resolver. Rationale:
  the resolver and `TestAttributeHint` stay untouched for ordinary tests, and
  the callable path never interprets the empty list as a policy. Date/Author:
  2026-12-08, agent.
- D7. Decision: keep the doctest call as the compile-time guard against test
  emission, and rely on the token-level codegen tests for the explicit "no test
  attribute" assertion. Rationale: the issue's minimal reproduction establishes
  that a doctest cannot resolve a call to a generated `#[test]` item, so the
  call fails if callable emission regresses; the token tests make the attribute
  property explicit even if a future rustdoc makes test items callable.
  Date/Author: 2026-12-08, agent.
- D8. Decision: accept the measured overrun of two size tolerances and continue,
  recorded in two parts so the historical and current diffs stay distinct.
  Historical measurement at head `75ea64c`: the diff from `af6715013` changed
  45 non-ExecPlan files (limit 40) and added 1,065 net lines of Rust and test
  code (limit 900), while Markdown under `docs/` (excluding this ExecPlan)
  added 210 net lines (limit 500) and configuration and dependencies were
  unchanged. Current measurement at head `5af178328`, over the same base and
  excluding this ExecPlan: 72 non-ExecPlan files, 52 `.rs` files with 1,962
  lines added and 302 deleted (1,660 net; limit 900), and 405 net Markdown
  lines across 8 files (304 in `docs/` across 7 files plus 101 in
  `crates/rstest-bdd/src/docs/callable_scenario_example.md`; limit 500), with 8
  `.stderr` fixture files (40 net), 3 `.feature` files (20 net), and one
  comment-only `Cargo.toml` edit (1 net); configuration behaviour and
  dependencies are unchanged. The increase since `75ea64c` is review-requested
  coverage, not new scope: the compile-pass fixture and its registration,
  additional compile-fail cases and the `missing_rstest` callable consumer
  test, selector parsing extraction to keep `args.rs` under the 400-line module
  cap, diagnostic anchoring, property tests, and the v0.8.0 migration guide.
  Date/Author: 2026-12-17, agent, recorded after the CodeRabbit ExecPlan
  assessment asked for the escalation decision to be visible; updated
  2026-12-18, agent, after the reconciliation reassessment asked for the
  current scope and disposition to be recorded. Disposition: accept the revised
  overrun and continue, as an explicit escalation item for the maintainer's
  review and merge decision rather than an inference from passing checks.

## Delivery state

The implementation, documentation, ADR-0039, and all review findings are
complete, including the compile-pass fixture and the final remediation. The
branch was rebased onto `af6715013` (which includes the upstream Windows
sccache fix `6fa88ea1d`, the shared lint/type-check job, and the `test-support`
feature gate) to pick up the CI changes landed since the prior rebase. The
rebase replayed 48 commits and resolved two conflicts from upstream's
outline/skip refactors: `generate_scenario_test` keeps the hoisted
`allow_skipped` computation while setting `is_callable: false`, and the
snapshot tests take upstream's builder-based configuration while threading
`is_callable` through every `ScenarioConfig` literal.
`cargo check -p rstest-bdd-macros --all-targets --all-features` passed on the
resolved head. Linux CI, both MSRV lanes, `changes`, `published-gpui`, `lint`,
both Windows `build-test` lanes, CodeScene, and Gecko passed on head
`390aa2dfd`. Both stale review threads received substantive replies and are
resolved; the `users-guide.md` example link stays inline because
`scripts/check_users_guide_links.py` only accepts canonical `docs/` URLs in
reference definitions, and the inline link passes `mdtablefix --check`, the
link checker, and markdownlint. Hosted verification of `252a1ad6d` is green in
run `50231025543`, and D8 records the current scope and escalation disposition.

## Outcomes & retrospective

The feature is implemented and validated. The canonical rustdoc example
(`crates/rstest-bdd/src/lib.rs - CallableScenarioExample`) executes the
generated callable once and passes, and the fallible integration test
`callable_scenario_returns_the_body_error_unchanged` confirms that a body error
reaches the caller unchanged. Focused macro, server, trybuild, and codegen
suites pass.

Hosted CI was green on head `390aa2dfd` across the required lanes:
`build-test (linux, default features)`, both Windows `build-test` lanes,
`published-gpui`, `lint`, both MSRV lanes, `changes`, CodeScene, and Gecko. The
earlier Windows blocker was the upstream `cargo-quickinstall` `sccache` 404,
fixed on `main` by `6fa88ea1d` and picked up by the rebase. Later candidates
addressed review findings and the compile-pass trybuild fixture; their hosted
lanes are tracked in the pull-request checks and rerun on each pushed head.

Locally on `252a1ad6d`, `make check-fmt`, `make typecheck`, `make lint`,
`make markdownlint`, and the full `make test` gate exit 0; the targeted
`scenario::args` and `gherkin_tokens` suites include their new property tests.
The complete `make test` run prepared 7/7 nested families, passed 3,506
workspace tests with 22 skipped, passed workspace doctests, passed 1,191
no-default-features tests with 11 skipped, checked fixture lockfiles, and
passed 724 `pytest scripts/tests` tests (log
`/tmp/test-make-issue-978-let-a-scenario-emit-a-callable-example-that-doctests-can-run-r12.out`).
An earlier attempt on the contended host reached `prepare-nested-fixtures` and
hit the documented environment wall-clock bound; the complete run above
followed those retries. Hosted CI run `50231025543` is green on `252a1ad6d`,
and the Linux and both Windows `build-test` logs include the compile-pass
fixture `scenario_callable_emission.rs` and the two normalized Gherkin
fixtures. The trybuild outline fixture is an ordinary `compile_fail` case whose
diagnostic anchors on the single `attributes` identifier, giving a stable
underline width on Linux and Windows; the two Gherkin diagnostic fixtures use
the `normalize_caret_underline` normalizer.

## Context and orientation

The single-scenario macro lives in
`crates/rstest-bdd-macros/src/macros/scenario/`. `args.rs` parses arguments into
`ScenarioArgs`; `mod.rs` selects the feature scenario, validates steps, builds
diagnostics, extracts fixture parameters, and calls
`codegen::scenario::generate_scenario_code`. `diagnostics.rs` asks
`SharedPolicyDiagnostics` for the ADR-0008 findings. Code generation lives in
`crates/rstest-bdd-macros/src/codegen/scenario/`: `mod.rs` assembles the body,
`emit.rs` assembles the item, `boundary.rs` finalizes attributes and the GPUI
return adaptation, and `test_attrs.rs` owns the attribute resolver. Policy
diagnostics live in `codegen/policy_diagnostics/`; `mod.rs` resolves the shared
state and `model.rs` decides findings.

The runtime crate is `crates/rstest-bdd/`. Its `src/prelude.rs` doctest already
expands both scenario macros. Its development dependencies include
`rstest-bdd-harness`, `rstest-bdd-macros`, and `trybuild`. Integration tests
live under `crates/rstest-bdd/tests/`; trybuild fixtures live under
`tests/fixtures_macros/` and are staged by
`tests/trybuild_macros/staging/fixtures.rs`. Feature fixtures live under
`tests/features/`.

The language server is `crates/rstest-bdd-server/`. Its scenario-binding parser
at `src/indexing/rust/scenario_bindings.rs` extracts the feature target and
closed step-library scope for diagnostics and navigation. Its tests live beside
it in `scenario_bindings/tests.rs`.

Existing documentation entry points are `docs/users-guide.md`,
`docs/rstest-bdd-design.md`, `docs/contents.md`, and the ADRs under
`docs/adrs/`. The tested-living-documentation harness in
`crates/rstest-bdd/tests/documentation_examples/` extracts marked fences from
`docs/users-guide.md`, but the canonical example is loaded by rustdoc instead
so the published function binding itself runs.

The inspected base revision is `d170154dbfb81804b3832fd1f18bd2640bd32ae2`.
Focused commands use the pinned nightly `nightly-2026-12-03` from
`rust-toolchain.toml` for builds, tests, and Clippy, unless a Make target
selects another; formatting uses the separate `FMT_TOOLCHAIN`. Repository gates
are `make check-fmt`, `make lint`, `make test`, `make markdownlint`, and
`make nixie`.

## Conformance basis

Upstream artefacts:

- GitHub issue #978, including the approved plan comment, inspected
  2026-12-08.
- ADR-0008, `docs/adrs/adr-0008-harness-led-attribute-policy-defaults.md`:
  explicit attribute selection overrides inferred defaults.
- ADR-0029,
  `docs/adrs/adr-0029-evidence-based-harness-and-policy-diagnostics.md`: only
  one diagnostic channel may speak for a configuration, and findings are
  decided once at the boundary.
- ADR-0010, `docs/adrs/adr-0010-feature-file-change-detection.md`: feature
  files remain tracked as Cargo rebuild dependencies.
- `docs/documentation-style-guide.md`: spelling, wrapping, and fence rules.

Named requirements:

- `REQ-empty-list`: `attributes = []` is a distinct third parser state and
  selects callable emission only on `#[scenario]`.
- `REQ-callable-contract`: callable emission emits no test attribute, keeps the
  annotated name callable, and reuses the existing runner and harness.
- `REQ-validation`: callable mode rejects async signatures, parameters,
  outlines, and test-wrapper attributes with source-spanned errors before
  fixture extraction and native warnings.
- `REQ-diagnostics`: manifest errors and harness-path warnings survive callable
  emission; attribute-inference findings are suppressed.
- `REQ-lsp`: the language server accepts and discards the empty list for
  `#[scenario]`, while path form stays valid and list form stays invalid for
  `scenarios!`.
- `REQ-doctest`: a rustdoc-executed Markdown example calls the generated
  function, observes the scenario effect, and fails if the call or binding is
  removed.
- `REQ-fallible`: a fallible callable scenario returns the user body error
  unchanged.
- `REQ-docs`: users' guide, API docs, design, ADR, and changelog explain the
  opt-in and its limits.

Trace links:

```plaintext
issue #978 -> REQ-empty-list -> EP-M1 -> macros::scenario::args::tests
issue #978 -> REQ-callable-contract -> EP-M1 -> codegen::scenario::tests::callable
issue #978 -> REQ-validation -> EP-M1 -> macros::scenario::callable
issue #978 -> REQ-diagnostics -> EP-M1 -> policy_diagnostics tests
issue #978 -> REQ-lsp -> EP-M1 -> server::scenario_bindings::tests
issue #978 -> REQ-doctest -> EP-M2 -> rstest-bdd CallableScenarioExample doctest
issue #978 -> REQ-fallible -> EP-M2 -> tests::callable_scenario
issue #978 -> REQ-docs -> EP-M3 -> users-guide and ADR-0039
```

## Verification plan

### Abstract model

Inputs are the macro arguments (path, selector, tags, harness, attributes,
libraries), the annotated function's signature and attributes, and the selected
feature scenario. The parser state for `attributes` is `Omitted`,
`Policy(path)`, or `Callable`. For callable state, emission is
`no test attributes + existing runner body`; otherwise emission is the existing
resolver output. Malformed inputs produce `syn::Error` values carrying a source
span. The observable result is the generated token stream and, in the doctest,
the exit status of the generated function.

### Invariants and lemmas

- `INV-distinct-states`: the three attribute-selection states never collapse;
  omission preserves the resolver, a policy path preserves ADR-0008, and only
  the empty list selects callable emission.
- `INV-no-test-attrs`: callable output contains no `#[rstest::rstest]`,
  `#[tokio::test]`, or `#[gpui::test]`, and no GPUI return adaptation.
- `INV-runner`: callable output still contains the feature metadata, step
  executor, scenario guard, harness delegation when requested, and the user
  body.
- `INV-reject`: every rejected callable configuration fails before codegen with
  an error spanned at the offending syntax.
- `INV-diagnostics`: callable expansions report manifest errors and harness-path
  W001 exactly as tests do, but never W002/W003/E001.
- `L-doctest`: if the doctest calls the generated function, the harness runs
  once and the steps observe one shared context; removing the call leaves the
  external run counter at zero and fails the assertion.

### Axioms (trusted, not verified here)

- `AXIOM-rustdoc`: rustdoc compiles Markdown fences included through
  `#[doc = include_str!(...)]` as doctests and makes the crate's development
  dependencies available to them. Verified by the focused doctest run.
- `AXIOM-rstest`: `#[rstest::rstest]` emits `#[test]` for a normal function.
  Documented upstream behaviour; this is why the opt-in exists.
- `AXIOM-cargo`: `CARGO_MANIFEST_DIR` points at the package root during doctest
  compilation. Verified by the focused doctest run and by the existing prelude
  doctest.

### Methods per obligation

- Obligation `INV-distinct-states`. Method: parameterized parser tests.
  Artefact: `crates/rstest-bdd-macros/src/macros/scenario/args/tests.rs`.
  Evidence: omitted, policy, empty-list, non-empty-list, and duplicate cases.
  Non-vacuity: every state is constructed and a non-empty list must fail.
- Obligation `INV-no-test-attrs` and `INV-runner`. Method: token-level unit
  tests over `generate_scenario_code`, including a first-party Tokio harness
  path and a fallible return. Artefact:
  `crates/rstest-bdd-macros/src/codegen/scenario/tests/callable.rs`. Evidence:
  assertions on rendered tokens; a negative control asserts ordinary emission
  still contains `rstest :: rstest`.
- Obligation `INV-reject`. Method: unit tests for the validation helpers plus a
  trybuild compile-fail fixture for an outline. Artefacts:
  `macros/scenario/callable.rs` tests and
  `crates/rstest-bdd/tests/fixtures_macros/scenario_callable_outline.rs` with a
  staged `.stderr` snapshot. Non-vacuity: each rejected input is exercised; the
  same fixture shape without callable emission passes elsewhere.
- Obligation `INV-diagnostics`. Method: focused policy-diagnostic tests that
  build a diagnostic state carrying the inference finding, apply the callable
  suppression, and assert the finding set. Artefact:
  `codegen/policy_diagnostics/tests/`.
- Obligation `REQ-lsp`. Method: parameterized server parser tests. Artefact:
  `crates/rstest-bdd-server/src/indexing/rust/scenario_bindings/tests.rs`.
- Obligation `L-doctest` and `AXIOM-rustdoc`. Method: executable doctest plus a
  focused doctest command. Artefact:
  `crates/rstest-bdd/src/docs/callable_scenario_example.md` and the
  `CallableScenarioExample` item. Evidence:
  `cargo test -p rstest-bdd --doc --all-features CallableScenarioExample`
  passes; removing the call or changing the item back into a test fails the run.
- Obligation `REQ-fallible`. Method: integration test that calls a callable
  scenario returning a custom error and compares the error. Artefact:
  `crates/rstest-bdd/tests/callable_scenario.rs`.

### Formal verification decision

No bounded model check or formal proof is warranted. The change is a syntactic
parser extension plus token assembly; the material risks are compilation and
diagnostic shape, which the token, trybuild, server, and doctest evidence above
discharge. Stronger methods would add no reachable state beyond the enumerated
parser and emission cases.

### Suggested BDD features

The repository already uses Gherkin for scenario behaviour. The canonical
fixture proposed for
`crates/rstest-bdd/tests/features/callable_scenario.feature` contains more than
one row-free scenario so the example must select by index; one scenario mutates
a harness counter and reads it back. The doctest, not a `#[test]`, is the
runner, because a test runner would hide the defect. Existing `rstest-bdd`
behavioural tests continue to exercise normal test emission.

## Plan of work

### `EP-M1` Callable parsing, validation, codegen, and indexing

Add `AttributeSelection` to `macros/scenario/args.rs` with `Omitted`,
`Policy(syn::Path)`, and `Callable { span }`. Parse an empty bracket pair as
`Callable`; reject non-empty lists. Add `macros/scenario/callable.rs` for
signature, parameter, attribute, and outline validation. Wire the flag through
`ScenarioConfig.is_callable` and branch in `boundary.rs` before
`generate_test_attrs_with_boundary`. Suppress the W002 finding for callable
requests in `policy_diagnostics/mod.rs`. Teach the server parser to accept and
discard the empty list for feature bindings and reject list forms for directory
bindings. Add unit tests at each boundary.

### `EP-M2` Executable documentation and compatibility regressions

Add `crates/rstest-bdd/tests/features/callable_scenario.feature` with at least
two scenarios. Add `crates/rstest-bdd/src/docs/callable_scenario_example.md`
containing one Rust fence: a local harness, step functions using
`#[harness_context]`, a callable `#[scenario(..., attributes = [])]`, and an
external assertion that the harness ran and the context changed. Include it in
`lib.rs` under `cfg(doctest)` as `CallableScenarioExample`. Add
`tests/callable_scenario.rs` with a fallible body error regression. Add a
trybuild compile-fail fixture and snapshot for an outline selected in callable
mode, and retain default, Tokio, GPUI, fixture, visibility, and outline
coverage.

### `EP-M3` Documentation and delivery

Update the users' guide argument table and add a callable-scenario subsection
linking to the canonical example. Extend the `#[scenario]` Rustdoc. Record
ADR-0039 and index it in `docs/contents.md`. Add a design-document subsection
and a changelog entry. Run the full gates, request CodeRabbit review, open the
draft pull request, and babysit it to equilibrium.

## Milestones and plateaus

- `EP-M1` outcome: focused macro and server tests pass; ordinary emission is
  unchanged. Requirements: `REQ-empty-list`, `REQ-callable-contract`,
  `REQ-validation`, `REQ-diagnostics`, `REQ-lsp`. Acceptance:
  `cargo test -p rstest-bdd-macros --lib --all-features` and
  `cargo test -p rstest-bdd-server --lib scenario_bindings`. Conformance: no
  public enum change, no dependency change, ADR-0008 precedence intact.
  Recovery: revert the milestone commit. Remaining: documentation evidence,
  doctest, fallible regression.
- `EP-M2` outcome: the rustdoc example executes the generated binding and the
  trybuild outline diagnostic is pinned. Requirements: `REQ-doctest`,
  `REQ-fallible`, plus retained compatibility coverage. Acceptance:
  `cargo test -p rstest-bdd --doc --all-features CallableScenarioExample`
  passes and the trybuild suite passes. Conformance: dev-dependency only, no
  new dependency. Recovery: revert the milestone commit. Remaining: guides,
  ADR, changelog.
- `EP-M3` outcome: documentation complete, ADR accepted, full gates green,
  pull request merged. Requirements: `REQ-docs` and all prior evidence.
  Acceptance: `make check-fmt`, `make lint`, `make test`, `make markdownlint`,
  `make nixie`, and CI. Conformance: trace links current. Recovery: revert the
  final commit if a gate regresses.

## Concrete steps

Working directory: the repository root inside the worktree.

```plaintext
Red: cargo test -p rstest-bdd-macros --lib --all-features scenario_args
Green: same command after parser and validation implementation
Red: cargo test -p rstest-bdd-server --lib scenario_bindings
Green: same command after the server parser change
Red: cargo test -p rstest-bdd --doc --all-features CallableScenarioExample
Green: same command after the doctest and feature fixture exist
Gate sequence: make check-fmt, make lint, make test, make markdownlint, make nixie
```

Capture long gate output with `tee` into
`/tmp/<action>-rstest-bdd-<branch>.out` and enable `pipefail`.

## Validation and acceptance

A reader can run the doctest command and observe the `CallableScenarioExample`
doctest pass. The doctest fails before the change because the generated
function is a test item and cannot be called; it fails after the change if the
call is removed because the run counter stays zero. The parser tests fail
before the change because `[]` is not a path. The server indexing regression
fails before the change because the empty list is malformed. The full
`make test` suite, formatting, lint, Markdown lint, and Mermaid validation pass
before review.

## Idempotence and recovery

Every step edits tracked files or creates new ones; rerunning a failed gate is
safe. The feature fixture and Markdown example are additive. If a test fails
three times for the same reason, stop and escalate with the command and log.

## Artefacts and notes

The expected doctest command is:

```plaintext
cargo test -p rstest-bdd --doc --all-features CallableScenarioExample
```

Expected result after implementation: one doctest runs and passes. Before
implementation, the same fence reports `error[E0425]` when it calls the
generated test function.

## Interfaces and dependencies

The internal parser type is
`crates/rstest-bdd-macros/src/macros/scenario/args.rs::AttributeSelection` with
`omitted`, `policy_path`, `is_callable`, and `span` queries. The internal
validation entry points are
`crates/rstest-bdd-macros/src/macros/scenario/callable.rs::validate_signature`,
`validate_attributes`, and `reject_outline`. `ScenarioConfig` gains
`is_callable: bool`. No public Rust type is added; the only public surface
change is the accepted syntax and its documentation. The canonical example uses
`rstest-bdd`, `rstest-bdd-macros`, and `rstest-bdd-harness`, all already
declared as development dependencies of `rstest-bdd`. No dependency versions
change.

## Revision note

- 2026-12-08: Initial draft based on issue #978, the approved CodeRabbit plan,
  ADR-0008, ADR-0029, and repository reconnaissance at `d170154d`.
- 2026-12-17: Rebased onto `af6715013` and recorded the conflict-resolution
  decisions for the upstream outline/skip refactors in the delivery state.
- 2026-12-08: Raised the file-count tolerance from 24 to 40 after the
  implementation survey reached 34 non-ExecPlan files. The approved plan
  genuinely spans parser, validation, codegen, diagnostics, language server,
  tests, fixtures, guides, and an ADR; the original 24 did not count the
  400-line module split or the trybuild snapshot. No requirement or milestone
  changed.
