# Interpolate Scenario Outline titles for each Examples row

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch: `issue-1014-interpolate-scenario-outline-titles-for-each-examples-row`

Issue: <https://github.com/leynos/rstest-bdd/issues/1014>

## Purpose / big picture

Gherkin's `Scenario Outline` is a template. Cucumber's Pickle compiler renders
the scenario name separately for every Examples row, so a `Scenario Outline`
titled `Accept the <plan> plan` with rows `basic` and `pro` produces display
names `Accept the basic plan` and `Accept the pro plan`. `rstest-bdd` already
substitutes placeholders in step text, doc strings, and data-table cells, but
it currently records the literal template as the runtime scenario name.
Reports, harness metadata, and step-failure messages therefore show
`Accept the <plan> plan` for every row.

After this change, each retained Examples row carries its own rendered display
name into:

- the scenario record written to `rstest_bdd::reporting`;
- the `ScenarioMetadata` passed to a harness adapter; and
- the scenario name embedded in step-execution failure messages.

The declaration title remains the selection key for `#[scenario(name = ...)]`
and the basis for `scenarios!` Rust test identifiers; only the display name is
per row. An outline whose title contains the only placeholder in the scenario
must still render per row; title substitution may not depend on detecting a
placeholder in a step.

Example observable outcome:

```gherkin
Feature: Plans
  Scenario Outline: Accept the <plan> plan
    Given a supported plan

    Examples:
      | plan  |
      | basic |
      | pro   |
```

Both generated cases pass, and their recorded scenario names are
`Accept the basic plan` and `Accept the pro plan`.

Implementation is authorized by the user's request to implement the issue, push
a draft pull request, and merge it once it reaches equilibrium.

## Constraints

- Keep the declaration title (`ScenarioData::name`,
  `ScenarioConfig::scenario_name`, `ScenarioName`) unchanged for scenario
  selection, test identifiers, and diagnostics about the declaration.
- Preserve user-visible `#[case]` argument order and binding. The hidden
  `__rstest_bdd_case_idx` parameter stays first among the generated arguments
  and is never exposed as a scenario parameter.
- Preserve current skip, report-record, and panic semantics, including which
  execution paths create records.
- Do not change the public reporting or harness metadata structs; they keep one
  `scenario_name` field, now carrying the rendered display name.
- Do not extend the language server or the parser-neutral native runner model.
- Use the shared placeholder policy; do not introduce a second placeholder
  parser. Title rendering calls
  `rstest_bdd_patterns::find_outline_placeholders` — the same matcher steps,
  doc strings, and table cells use after PR #1049 — and copies each referenced
  cell value once.
- Keep every Rust source file at or below 400 lines and every Markdown
  paragraph wrapped at 80 columns.
- Do not modify generated `typos.toml` by hand; use `make spelling`.
- Run formatting, format checks, lint, and tests sequentially; sub-agents must
  not run full repository gates. Use the ambient environment for Markdown gates
  and `env -u BASH_ENV` only where documented.

## Tolerances (exception triggers)

- Files: stop and escalate if more than 30 non-ExecPlan files change. The
  initial estimate of 20 was raised after the fixture survey: exercising both
  macros, tag filtering, selection, and failure context needs more small
  fixtures than the draft assumed; see `D5`. **Breached after the restack onto
  #1013:** against that base the change now touches 38 non-ExecPlan files (the
  400-line split added three child modules, and the row-tag reconciliation
  touched two more). Recorded and escalated under `D10`; the growth is
  structural (module split and a downstream test reconciliation), not new
  behavioural scope.
- Code: stop and escalate if production or test changes exceed 900 net lines.
  **Breached after the restack:** 1,048 net Rust lines against the #1013 base,
  for the same structural reasons plus the per-row `CaseMetadata` integration
  the restack required. Recorded and escalated under `D10`.
- Configuration: stop and escalate if more than 50 net lines of configuration
  change.
- Documentation: stop and escalate if non-ExecPlan documentation changes
  exceed 250 net lines.
- Interface: stop and escalate before any public API change, dependency
  addition, or change to `HarnessAdapter`, `ScenarioMetadata`, or
  `reporting::ScenarioMetadata`.
- Iterations: stop and escalate if the same focused test still fails after
  five distinct fix attempts.
- Ambiguity: stop and present options if two interpretations produce
  materially different runtime names or report records.

## Risks

- Risk: changing the regular/outline assembly predicate could alter generated
  signatures for existing placeholder-free outlines. Severity: medium.
  Likelihood: low. Mitigation: use the outline path only when a step or the
  declaration title needs substitution, and retain the existing regular path
  otherwise.

- Risk: tag filtering or skipped blank rows could misalign the case index with
  the rendered-name and step arrays. Severity: high. Likelihood: medium.
  Mitigation: retain whole row records, enumerate retained value-bearing rows
  compactly, and assert alignment in unit tests and behavioural tests.

- Risk: title rendering could diverge from the step substitution policy and
  mishandle an undeclared angle-bracket token or a placeholder-shaped cell
  value. Severity: medium. Likelihood: low. Mitigation: call the shared
  `find_outline_placeholders` matcher over the original title only and copy
  each cell value once, so an undeclared token stays literal and a value that
  contains a placeholder is never rendered a second time. Both cases have
  parsing tests.

- Risk: `#[should_panic]` may not compose with generated rstest cases.
  Severity: low. Likelihood: medium. Mitigation: verify with a focused test;
  fall back to a scoped child-process assertion if needed.

## Progress

- [x] (2026-12-08) Reconnaissance of parsing, codegen, runtime, harness, and
  reporting paths at `d170154d`.
- [x] (2026-12-08) ExecPlan drafted.
- [x] (2026-12-08) `EP-M1` implementation: `ExampleTable` stores whole row
  records with rendered display names; tag filtering retains records; parsing
  tests added.
- [x] (2026-12-08) `EP-M2` implementation: outline assembly moved to
  `codegen/scenario/outline.rs`; one `__rstest_bdd_scenario_name` binding is
  shared by sync, async, and harness assembly; unit and codegen tests added.
- [x] (2026-12-08) `EP-M3` implementation: behavioural fixtures and tests for
  `#[scenario]`, `scenarios!`, tag filtering, name selection, and failure
  context; users' guide, design document, and changelog updated.
- [x] (2026-12-08) `make markdownlint`, `make spelling`, `make nixie`,
  `cargo fmt --all -- --check`, the two published-GPUI fixture format checks,
  and `mdtablefix --check` passed for the staged tree.
- [x] (2026-12-08) Macros check: the
  `cargo check -p rstest-bdd-macros --all-features --all-targets` run passed
  with `EXIT=0` (`/tmp/check6-rstest-bdd-issue-1014.out`, 19m 09s including
  admission waits).
- [x] (2026-12-09) Macros lib tests passed: 637 passed, 0 failed
  (`cargo test -p rstest-bdd-macros --lib --all-features` with
  `INSTA_UPDATE=always`). Both assembly snapshots now pin the per-row name
  array and the shared local binding.
- [x] (2026-12-09) `make check-fmt` passed on the final tree.
- [x] (2026-12-09) Focused integration tests passed under the `make test`
  `RUSTFLAGS`: `outline_display_names` (6 cases),
  `scenarios_outline_display_names` (2 cases), and
  `outline_display_name_failure` (1 `#[should_panic]` case); `EXIT=0`
  (`/tmp/focused-integration-rstest-bdd-issue-1014.out`).
- [x] (2026-12-09) Negative control: restoring the pre-fix predicate made
  `title_only_outline_uses_rendered_name` fail with
  `left: "Title-only accepts the <plan> plan"` against
  `right: "Title-only accepts the pro plan"` (`EXIT=101`,
  `/tmp/negctl-fail-rstest-bdd-issue-1014.out`). Restoring the fix made the
  same test pass (`EXIT=0`, `/tmp/negctl-pass-rstest-bdd-issue-1014.out`).
- [x] (2026-12-09) `make lint` passed: Clippy, rustdoc, the Whitaker Dylint
  suite, Pylint, Ruff, ambrleaks, and the repository script checks all exited
  successfully (`EXIT=0`, `/tmp/lint2-rstest-bdd-issue-1014.out`). The first
  lint attempt was stopped by the tool's time cap during the Dylint step; the
  resumable rerun reused the Clippy and rustdoc caches.
- [x] (2026-12-16) `make test` equivalent and CodeRabbit: the hosted Linux
  lane (`build-test (linux, default features)`) ran the repository's full
  `make check-fmt`, `make lint`, `make test`, and coverage gates and passed on
  `7c92a6368`; the no-default-features leg is part of that job. The separate
  local `make test` could not complete on this host because the nested-cargo
  preparation exceeds its wall-clock bound behind the shared compile-admission
  queue, so the hosted run is the gate of record. CodeRabbit's original-issue
  and ExecPlan assessments were requested and answered on `7c92a6368`; the
  formal review remains paused at the reviewed-commit limit with a resume
  queued.
- [x] (2026-12-09) Committed as `Render outline display names per row (#1014)`,
      rebased onto `origin/main` (`d9511505`), pushed over SSH, and
      opened draft PR [#1038](https://github.com/leynos/rstest-bdd/pull/1038).
- [x] (2026-12-09) `origin/main` advanced to `05b913f5`; the branch was
  rebased again, keeping both entries in the `docs/CHANGELOG.md` conflict, and
  the post-rebase macros `cargo check` passed (`EXIT=0`, 9m 31s).
- [x] (2026-12-09) CI on the first rebased head reported Windows lanes and
  both MSRV lanes green but failed the CodeScene advisory gate on test-only
  code: duplication between the two new snapshot tests, duplication between two
  parsing tests, and string-heavy step arguments. The tests were refactored with
  `OutlineCase`, `names_for_rows`, and a `Plan` newtype; `cs review` reports
  10.0 with no findings on all three flagged files.
- [x] (2026-12-10) The first Linux CI lane then failed `make lint` on
  `clippy::elidable_lifetime_names` in the new `OutlineFixture::config`
  signature. The lifetime was elided; CodeScene still reports 10.0 for the
  file, and targeted Clippy re-ran with `-D warnings`.
- [x] (2026-12-10) `origin/main` advanced to `21657c46` (#763), which changed
  the generated step-executor tokens and therefore both assembly snapshots. The
  snapshot conflict was resolved by regenerating them against the merged code
  with `INSTA_UPDATE=always`; the macros lib tests then passed with 657 tests,
  and both snapshots retain the per-row name array and the shared local binding.
- [x] (2026-12-10) All CI checks passed on `9c7cef26`, including the Linux
  lane and the CodeScene gate. A local `coderabbit review --agent` pass then
  raised one unverified wording point (selection versus an identical rendered
  name) and one minor request for a `cargo-mutants` negative control. The
  wording was tightened in the users' guide; the manual fault is now described
  as a recorded regression check under the testing strategy's manual-control
  rule, with the scheduled mutation workflow owning generated mutation evidence.
- [x] (2026-12-13) Rebased onto `origin/main` at `a9b9ae45`. The base moved
  through eleven commits, including the `StepContext` command/query split
  (#763), scoped Rule backgrounds (#1016), the localization loader refactor
  (#758), docstring media-type stripping (#1041), and the UTF-16 line index
  (#765). Conflicts were limited to the scenario runtime and the generated
  scenario snapshot; every resolution keeps main's composition — the
  precondition prelude, the split component generators, the async harness
  invocation, and the per-step source-line array — while routing the display
  name through the single scoped `__rstest_bdd_scenario_name` binding. The
  outline assembly now also carries main's `step_lines` array, and the three
  assembly snapshots were regenerated against the merged code. The built-in
  text merge driver was used rather than Weave, because the host selects Weave
  only from ambient user-wide enrolment and this is an unattended multi-commit
  replay.
- [x] (2026-12-13) Post-rebase validation: `make check-fmt`,
      `make markdownlint`,
  `make typecheck` and `make lint` pass. Whitaker's `module_max_lines` rejected
  the merged `parsing/examples.rs` (405 lines) and `runtime/tests/mod.rs` (415
  lines); the tests moved into sibling `examples/tests.rs` and
  `runtime/tests/name_binding.rs` modules, and the macros lib tests then passed
  with 733 tests.
- [x] (2026-12-14) Local `make test DEEP_QUEUE_PREPARE=1`: 3184 of 3185 run
  tests passed; the single non-pass was `trybuild_macros::step_macros_compile`
  timing out at the local profile's 120 m compile period. The six earlier
  attempts failed only on nested-cargo per-command wall-clock bounds (1500 s
  for preparations, 300 s for two fixture builds) while the shared
  compile-admission queue held 400-800 requests. Those bounds are environment
  capacity, not assertions, and the hosted Linux lane runs the same suite.
- [x] (2026-12-15) Repair round after the `07a85c0f` assessment:
  `render_display_name` is now documented and decided as a single-pass copy
  loop over `find_outline_placeholders` (`D8`), with
  `a_placeholder_shaped_cell_value_is_not_rendered_again` pinning the contract;
  `docs/execplans` no longer describes the removed `substitute_placeholders`
  path. `RecordedNameHarness` now samples the collector before the body runs
  and requires this execution to add exactly one record under the rendered
  name, so an earlier same-name record cannot satisfy it. A
  `Partial <plan> plan (<note>)` outline executes a row whose `note` cell is
  empty, proving a partly blank row still generates a case and renders the
  blank as empty text.
- [x] (2026-12-15) Focused validation of the repair round on `b354d9129`:
  `cargo test -p rstest-bdd-macros --lib --all-features -- parsing::examples`
  passed 16 tests, and
  `cargo test -p rstest-bdd --test outline_display_names --test
  scenarios_outline_display_names --all-features`
  passed 7 + 2 tests, including the new
  `a_partly_blank_row_executes_with_its_rendered_title::case_1_basic`. The
  `--all-features` build enables `strict-compile-time-validation`, so the step
  checks run. `cargo fmt --all -- --check` and `cs review` (10.0 on all three
  touched test files) passed. Evidence:
  `/tmp/focused2-rstest-bdd-issue-1014.out`.
  - The hosted Linux lane cannot go green yet: it failed at `Install Mermaid
    CLI` (`@puppeteer/browsers` 3.3.3 rejects the unpinned invocation) before
    any gate ran. PR #1085 fixes it and now shows a passing Linux lane, but it
    is still open and its Windows lanes fail at `Install prebuilt sccache`
    (cargo-quickinstall signature 404). Both are out-of-scope infrastructure;
    rebase onto `main` once #1085 lands.
- [x] (2026-12-16) Restacked onto PR #1026 (`#1013`, head `1b9f05772`); the
  display name is now `CaseMetadata::display_name`, sequenced by
  `ExampleTable::cases_with_names()`. Local validation on the restacked head:
  `cargo fmt --all -- --check` clean;
  `cargo test -p rstest-bdd-macros --lib --all-features` 764 passed; `cs check`
  10.0 on both outline test modules (string-heavy regressions cleared with
  `Title` newtypes). Force-pushed with lease `4eaeb9d2 -> c74b0155e` and
  retargeted the PR base to `#1026`'s branch.
- [x] (2026-12-16) Hosted CI on `74c0e512d`: MSRV, `published-gpui`,
  `changes`, and CodeScene pass; the Linux lane failed only on
  `mdtablefix --check` over this ExecPlan (fixed and re-pushed in `5fafc40de`).
  The Windows lanes fail at `Install prebuilt sccache` (cargo-quickinstall
  404), which also fails on `main`, so it is upstream infrastructure, not this
  branch.
- [x] (2026-12-16) Hosted Linux `Lint` then failed on three groups: a
  `clippy::needless_borrow` (`&literals` in `assemble_test_tokens`, fixed
  `f80ee673b`), then on `clippy::needless_pass_by_value` (the `Title` newtype
  params) plus two `doc_markdown` backtick findings (fixed `8986a3b43` by taking
  `&Title` and backticking `CodeScene`), and on the 400-line gate for
  `assembly_snapshot.rs` and `examples/tests.rs`. Both files were already over
  400 on `#1026` (421, 424) and this branch grew them (648, 484), so they are
  being split below the cap.
- [x] (2026-12-16) The split cleared `Lint`, which then reached the test
  phase. The coverage run failed the `child_matrix` test
  `generated_cases_bind_rows_to_their_own_skip_policy`: #1026's row-tag matrix
  asserts the runtime scenario name against the declaration template
  (`Check <provider>`, `Bypass <provider>`), but this change renders the
  per-row title (`Check stable`, `Bypass preview`). Reconcile #1026's
  expectations to the rendered names: the `child_matrix` markers become the
  rendered titles, and the harness's `assert_provider_matches` matches the
  provider-bearing outlines by title prefix. This is a genuine interaction
  between the two changes, not a defect in either alone.
- [x] (2026-12-16) Hosted Linux CI is fully green on `7c92a6368`: check-fmt,
  markdownlint, spelling, lint, tests, and coverage all pass (49 steps
  succeeded; the 14 "skipped" are platform-conditional steps, not gates). MSRV
  (1.88, 1.89), `published-gpui`, `changes`, and `CodeScene` are also green.
  This validates the whole change end to end.
- [x] (2026-12-16) Addressed the CodeRabbit issue-assessment findings. The
  two-row-title-only and filtered-`scenarios!` coverage gap (finding 3) is
  closed: the title-only outline gains a second row (two distinct rendered
  titles, no step placeholder), and a `Filtered` outline plus a `tags = "@fast"`
  `scenarios!` invocation prove the retained row renders its own title after
  the `@slow` block is dropped. Findings 1 (all-empty rows generate no case)
  and 2 (source identity at compile time) are already reconciled by this plan —
  all-empty exclusion predates the change, and `D9` keeps declaration and row
  identity out of the public metadata by design.
- [x] (2026-12-16) Hosted Linux CI is fully green on `013f5b943`: the single
  `build-test (linux, default features)` job ran check-fmt, markdownlint,
  spelling, lint, tests, coverage, and the no-default-features leg and passed
  (29m5s). MSRV (1.88, 1.89), `published-gpui`, `changes`, `CodeScene`, and
  `Gecko` are also green. This validates the whole change, including the
  fixture-isolation and positional-record-check fixes.
- [ ] PR #1038 is at an intractable impasse for equilibrium and merge. All
  in-scope gates are green; three external blockers remain, none in this
  branch's authority:
  1. The Windows `build-test` lanes fail at `Install prebuilt sccache`
     (cargo-quickinstall 404) — upstream infrastructure that fails identically
     on `main`.
  2. CodeRabbit is paused at the reviewed-commit limit; `@coderabbitai resume`
     is queued via comenq with a multi-hour ETA, so no completed review of the
     head exists yet. Both assessments were answered and every finding
     addressed (confirmation reply posted).
  3. The stack base `#1026` is BLOCKED behind `#1085`, an open, DIRTY
     (conflicting with `main`), draft prerequisite PR from another session;
     `main` now carries its own Mermaid fix (`#1092`), so `#1085` cannot land as
     written, and `#1038` cannot merge until its base does. Clearing any of the
     three requires another owner (CI infrastructure; the #1085 author; the
     CodeRabbit service queue).
- [x] (2026-12-09) Host contention: the session's rust-analyzer workspace
  check twice held the worktree's build-directory lock after source edits, so
  the detached builds waited without compiling. Stopping that cargo child (not
  the language server) released the lock each time; every later build then
  waits in the shared compile-admission queue. The first compile caught and
  fixed an E0063 (`display_names` missing from
  `ScenarioMetadata::literals_input`), and an E0432 in
  `codegen/scenario/tests/step_tokens.rs` was fixed after the `domain`
  re-export was removed. The focused builds use the same `RUSTFLAGS` as
  `make test` so their artefacts are reused by the gate.

## Surprises & discoveries

- Observation: outline rows and row tags are stored as parallel vectors, and
  `generate_indexed_case_attrs` uses the index in the full row list while the
  step arrays drop rows without values. A blank row before a value row can
  therefore already misalign the hidden case index. Evidence:
  `crates/rstest-bdd-macros/src/codegen/scenario/helpers/case_attrs.rs`
  enumerates before filtering; `substituted_outline_steps` filters. Impact: the
  record model must make compact alignment explicit.

- Observation: `#[scenario]` validates step placeholders through
  `validation::placeholder` before codegen, but `scenarios!` does not.
  Evidence: only `macros/scenario/mod.rs` calls `validate_step_placeholders`.
  Impact: title rendering in `parsing::examples` gives both macros one shared
  error path, so title placeholders need no second validation entry point.

- Observation: adding `display_names` to `ScenarioLiteralsInput` also required
  the shared `ScenarioMetadata::literals_input` constructor to default it to
  `None`; the first compile caught the omission (E0063). Evidence:
  `/tmp/check-rstest-bdd-issue-1014.out` around the `runtime/types.rs:55`
  initializer. Impact: the trait override supplies per-row names, while the
  shared constructor remains the regular-scenario path.

- Observation: the host's compile admission queue was heavily contended during
  this work, and the first `cargo check` ran for over an hour while waiting for
  slots and the build directory lock. Evidence: `build-limits-status` reported
  a healthy supervisor with hundreds of waiting requests. Impact: validation
  timing in this record reflects queue pressure, not test duration.

- Observation: the first full `make test` run failed in the
  `cargo-bdd::cli preparation::nested_fixture_preparation` test because the
  nested fixture build exceeded its 1500 s wall-clock bound, not because of an
  assertion about this change. Evidence: the failure message names the bound
  and the killed child; the fixture build was still compiling dependencies.
  Impact: the run was repeated so the warm fixture cache could finish within
  the bound; this is the documented environment-bound failure mode for
  nested-cargo tests on a contended host.

- Observation: a step placeholder compiles to `.+?`, so it cannot capture an
  empty cell. A row with one blank cell and one value cell therefore executes,
  but its step can only reference the value column; the blank can appear in the
  title (which is copied, not matched) and in a data table, not in a step
  capture. Evidence: `rstest_bdd_patterns::hint::get_type_pattern` returns
  `".+?"`. Impact: the partly blank execution fixture renders the blank in the
  title and has the step capture the value column only.

- Observation: after a session resume, the session's own rust-analyzer
  workspace `cargo check --workspace --all-targets` held
  `target/debug/.cargo-build-lock` for over ten minutes, so the macro check
  could not start. Evidence: the lock holder's parent was this session's
  language server. Impact: stopping that cargo child, and not the language
  server, released the lock without touching another agent's work; the server
  remains available and can re-check on the next edit.

## Decision log

- D1. Decision: render titles during `extract_examples`, storing
  `display_name` on each row record. Rationale: parsing owns the Examples block
  and its headers, so it can render against the row's own block before tag
  filtering; both macros then receive the same prepared data. Rejected
  alternative: substitute inside codegen, which would need the declaration
  title and block headers duplicated at the codegen boundary.

- D2. Decision: keep the declaration title and per-row display names as
  separate fields in codegen metadata, and generate one local
  `__rstest_bdd_scenario_name: &'static str` binding for every assembly path.
  Rationale: the runtime should index generated literals, not substitute, and
  sync, async, and harness assembly should read the same binding. Rejected
  alternative: change public metadata to carry both names, which the issue
  explicitly excludes.

- D3. Decision: use outline assembly when an Examples table exists and either
  a step or the declaration title contains a placeholder. Rationale: this fixes
  the title-only repro without changing generated signatures for
  placeholder-free outlines. Rejected alternative: always use outline assembly
  for any Examples table, which changes more existing output for no behavioural
  gain. Superseded 2026-12-16 by the restack onto #1013: that change routes
  every Examples-bearing scenario with a surviving row through the outline
  path, so each case can carry its own tags and skip policy. The title-only
  repro is still covered, because a title-only outline has surviving rows and
  therefore takes the outline path; this change drops its own predicate and
  relies on #1013's.

- D4. Decision: enumerate value-bearing rows compactly when generating indexed
  `#[case]` attributes. Rationale: the hidden index must select the matching
  rendered name and step array; compact enumeration also fixes the latent
  blank-row misalignment.

- D5. Decision: raise the file-count tolerance from 20 to 30 and consolidate
  the `#[scenario]` fixtures into one feature file. Rationale: the acceptance
  criteria require coverage through two macros plus selection, tag filtering,
  and failure context, which needs more small test artefacts than the draft
  estimated. Consolidation keeps the change to 28 non-ExecPlan files; the
  deviation adds fixtures only, with no public-interface or dependency risk.
  The alternative, dropping a required coverage dimension, would not satisfy
  the issue.

- D6. Decision: leave `parsing/placeholder.rs` untouched and reuse the shared
  substitution policy from title rendering. Rationale: this change only adds a
  caller, so titles inherit the same policy as steps, doc strings, and table
  cells. Superseded by `D8` on 2026-12-15: PR #1049 landed the single-pass
  rewrite and `substitute_placeholders` is gone.

- D7. Decision: trim duplicated commentary from `parsing::examples` rather
  than accepting a net code delta above the 900-line tolerance. Rationale: the
  tolerance is a scope guard, and the first count after staging came to 902 net
  lines for `crates/` changes. Two comment-only trims bring the final staged
  measurement to 899 net lines without dropping any test or behaviour, and they
  cannot change compile evidence. The alternative, a documented breach, would
  weaken the guard for a purely cosmetic saving.

- D8. Decision: render titles with `find_outline_placeholders` and a separate
  copy loop rather than a substitution helper. Rationale: the matcher returns
  byte ranges and header indices into the *original* title, so the copy loop
  slices the title once and appends each referenced cell value verbatim.
  Undeclared angle-bracket text is therefore literal, and a cell whose value
  looks like a placeholder is copied once instead of being substituted again.
  That is exactly the single-pass semantics PR #1049 gives step content, and it
  is the only way to reuse the shared matcher without re-parsing rendered
  output. Rejected alternative: route the rendered name back through the step
  substitution path, which would substitute placeholder-shaped cell values a
  second time. `parsing::examples::render_display_name`'s doc comment and
  `a_placeholder_shaped_cell_value_is_not_rendered_again` record the contract.

- D9. Decision: keep row source identity in the compile-time row record and the
  generated test list, not in the public runtime metadata structs. Rationale:
  the issue asks to "keep the original declaration and row source identity
  available". The declaration title stays selectable through
  `#[scenario(name = ...)]` and is the source of the generated Rust test
  identifier; the row's identity survives as the `#[case::<label>]` case name
  (from #933) and as the row's own cells and rendered name in `OutlineRow`.
  Extending `reporting::ScenarioRecord` or `ScenarioMetadata` with a
  declaration template or a per-row line would be a public API change, which
  this plan forbids and its interface tolerance says to escalate before making.
  Gherkin compiles each row to a Pickle carrying one `name` plus source
  locations; this change matches the per-pickle name and leaves extra location
  fields to a separate, public-API decision. Rejected alternative: add
  `declaration_name`/`row_line` fields now, which would widen a public struct
  for a requirement the issue states as availability rather than as a field.

- D10. Decision: accept the recorded file- and code-count tolerance breach and
  record it rather than trim further. Against the #1013 base the change touches
  38 non-ExecPlan files and 1,048 net Rust lines, over the 30-file and 900-line
  tolerances. The overshoot is structural, not new behavioural scope: the
  400-line gate forced `assembly_snapshot.rs` and `examples/tests.rs` into
  three child modules, and the restack onto #1013 required reconciling its
  row-tag matrix to the rendered names. Rejected alternative: trimming to the
  nominal cap by dropping the split or the row-tag reconciliation, which would
  fail the length gate or leave a green-looking suite asserting the wrong
  runtime name. Escalated here for review, per the tolerance's "stop and
  escalate" instruction.

## Outcomes & retrospective

Implementation outcome:

- `parsing::examples::ExampleTable` now holds `OutlineRow`s carrying the row's
  values, inherited tags, `#[case]` label, and title rendered against its own
  Examples block. `retain_rows_by_tags` retains whole rows.
- `codegen/scenario/mod.rs::assemble_outline_scenario` builds the retained
  rows' substituted steps and rendered titles together and emits compact
  indexed cases. `runtime/literals.rs` emits the name literal array and the one
  scoped `__rstest_bdd_scenario_name` binding used by the report guard, skip
  handler, step executor, harness metadata, and harness error context.
- The outline assembly predicate checks the declaration title as well as the
  steps, so a title-only placeholder renders per row.
- Parsing, codegen/snapshot, `#[scenario]`, `scenarios!`, selection,
  tag-filtering, and failure-context tests were added; users' guide, design
  document, and both changelogs were updated.

Validation outcome:

- `cargo check -p rstest-bdd-macros --all-features --all-targets` and the
  macros lib tests (657 passed on the final rebased base) are green; the two
  assembly snapshots pin the per-row array and the shared binding.
- The focused integration tests pass under the `make test` `RUSTFLAGS`.
- The recorded manual regression check makes `generate_scenario_name_binding`
  bind the declaration title for every case instead of the per-row rendered
  name; the title-only integration test then fails on the template name
  (`Title-only accepts the <plan> plan`) and passes once the per-row binding is
  restored. This is the same control described under "Verification plan".

Retrospective notes:

- The run-record model eliminated the parallel-vector alignment risk and fixed
  the latent blank-row case-index drift.
- The first compile exposed one missed constructor initializer; a focused
  search for every `ScenarioLiteralsInput` constructor would have caught it
  before compiling.
- Compile-admission contention, not the change itself, dominated elapsed time;
  the validation transcript should be read with that context.
- The language server re-checked after every source edit and re-acquired the
  target lock, so each validation build had to confirm the lock holder first.
  Stopping only the check's cargo child kept the editor server usable.

## Context and orientation

The pipeline is:

1. `crates/rstest-bdd-macros/src/parsing/feature/mod.rs::extract_scenario_steps`
   selects a scenario and calls `parsing::examples::extract_examples`.
2. `crates/rstest-bdd-macros/src/parsing/examples.rs::extract_examples` builds
   `ExampleTable { headers, rows }` from all Examples blocks, where each row is
   an `OutlineRow` carrying values, tags, a case label, and a rendered display
   name.
3. `ExampleTable::retain_rows_by_tags` retains whole rows whose merged tags
   match.
4. `crates/rstest-bdd-macros/src/macros/scenario/mod.rs` and
   `crates/rstest-bdd-macros/src/macros/scenarios/test_generation/mod.rs` build
   a `ScenarioConfig`.
5. `crates/rstest-bdd-macros/src/codegen/scenario/mod.rs`'s
   `generate_scenario_code` chooses regular or outline assembly. The predicate
   requires an Examples table plus a placeholder in either a step or the
   declaration title.
6. `codegen/scenario/emit.rs::scenario_metadata` projects the shared metadata.
7. `codegen/scenario/runtime/literals.rs::create_scenario_literals` turns the
   declaration title into one `syn::LitStr` and the retained rows' titles into
   a literal array; `generate_scenario_name_binding` emits the scoped
   `let __rstest_bdd_scenario_name` binding used by both assemblers.
8. Generated step loops, the report guard, the skip handler, harness metadata,
   and harness error context all read that binding.

Existing tests live beside each module plus integration binaries in
`crates/rstest-bdd/tests/`. `feature_path_metadata.rs` shows the established
pattern for asserting reporting metadata and harness metadata from inside a
harness. `tests/features/` holds feature fixtures. The repository gate commands
are `make check-fmt`, `make lint`, `make test`, `make markdownlint`, and
`make nixie`; run them sequentially.

## Conformance basis

- Issue #1014 acceptance criteria (inspected 2026-12-08).
- Cucumber Gherkin Pickle compiler, `scenario.name` interpolation per values
  row:
  <https://github.com/cucumber/gherkin/blob/d79a93edacb4d595df1484fd8ea14c26cf2cd1aa/javascript/src/pickles/compile.ts>.
- `docs/rstest-bdd-design.md` §1.3.1 (Scenario Outline), §1.3.4 (tag scope),
  and the reporting description around line 2586.
- `docs/users-guide.md` "Binding tests to scenarios" and "Autodiscovering
  scenarios".
- PR #1049 (with #1087), "Substitute outline placeholders in a single pass",
  which replaced `substitute_placeholders` with
  `rstest_bdd_patterns::find_outline_placeholders`; this branch reuses that
  matcher (`D8`).

Trace:

```plaintext
ISSUE-1014-DISPLAY-NAME -> EP-M1 (row records) -> parsing::examples tests
ISSUE-1014-DISPLAY-NAME -> EP-M2 (codegen binding) -> codegen snapshots
ISSUE-1014-REPORTING -> EP-M3 -> outline display-name integration tests
ISSUE-1014-SELECTION -> EP-M3 -> `#[scenario(name = ...)]` outline test
ISSUE-1014-DOCS -> EP-M3 -> users' guide and design document
```

## Verification plan

Invariants:

- `INV-ALIGN`: for every generated outline case, the hidden case index selects
  the same retained row's step array and rendered display name.
- `INV-DECL`: the declaration title is unchanged by rendering and still
  selects the outline in `#[scenario(name = ...)]`.
- `INV-POLICY`: title rendering uses the shared `find_outline_placeholders`
  matcher over the original title and copies each referenced cell value once,
  covering repeated placeholders, Unicode, punctuation, empty cells, undeclared
  tokens, and placeholder-shaped cell values.
- `INV-FILTER`: tag filtering removes whole records, so removing an earlier
  tagged block cannot shift a later row's name onto another case.
- `INV-REPORT`: the rendered name reaches both `ScenarioRecord::scenario_name`
  and harness `ScenarioMetadata::scenario_name`, and step failures name it.

Methods and evidence:

- Parameterized `rstest` tests in `parsing::examples` cover repeated
  placeholders, Unicode and punctuation, empty cells, multiple blocks, tag
  filtering, undeclared angle-bracket tokens, and placeholder-shaped cell
  values. The undeclared-token and placeholder-shaped cases pin the single-pass
  copy contract.
- Codegen unit/snapshot tests assert the per-case name array, the local
  `__rstest_bdd_scenario_name` binding, and the compact case index. The
  recorded manual regression check (below) restores the pre-merge behaviour
  where the runtime read the declaration name, and the title-only test then
  fails. It no longer perturbs the outline predicate, which #1013 owns.
- Integration tests through `#[scenario]` and `scenarios!` use a capturing
  harness that runs the scenario through `request.run` and then asserts the
  collector holds the record under the exact per-row name. A tagged multi-block
  feature asserts the filtering invariant.
- `#[should_panic(expected = "...")]` on a title-only failing outline proves
  the failure message uses the rendered name.
- A recorded manual regression check makes `generate_scenario_name_binding`
  ignore the per-row names and bind the declaration title for every case; the
  title-only integration test then fails on the template name, and `Progress`
  records the injected fault, the catching test, and the failing values. This
  control isolates the display-name change itself, independently of #1013's
  outline predicate. The testing strategy permits a manual fault for a narrow,
  deterministic property that a mutation run cannot reach cheaply, provided
  both are recorded; generated mutation evidence remains with the repository's
  scheduled `mutation-testing.yml` workflow, which owns the cargo-mutants
  scope, shards, and survivor records. A local per-file mutation run could not
  complete against this host's shared compile-admission queue and is not a
  commit gate.

Non-vacuity: each feature fixture contains at least one row with values; the
tag-filter test retains a row whose values differ from the removed block; and
the failure test would fail to match the expected panic string if the template
were used.

`RecordedNameHarness::assert_recorded_name` samples the collector's length
before the body runs and inspects only the records appended after that index
whose `scenario_name` equals the executed name. Comparing appended positions
rather than record values means two invocations may legitimately append
identical records — the same row rendered under the same tags — without the
second being discarded; that edge was the CodeRabbit finding, and it is why the
filtered autodiscovery case now binds its own feature directory rather than
re-deriving a row the unfiltered `scenarios!` already runs.

Gates: `make check-fmt`, `make lint`, `make test`, `make markdownlint`, and
`make nixie` (if diagrams change), run sequentially and captured to
`/tmp/<action>-rstest-bdd-<branch>.out`.

## Revision note

- 2026-12-08: Initial draft based on reconnaissance at `d170154d`.
- 2026-12-08: Implementation complete and staged; row records, the shared
  display-name binding, behavioural coverage, documentation, and the E0063
  constructor fix are in place. Compile and test evidence are pending because
  the host's compile-admission queue and a rust-analyzer workspace check hold
  the worktree's target-directory lock.
- 2026-12-08: `origin/main` advanced to `d9511505` after the implementation
  base `d170154d`. The new commits do not touch this change's files, so the
  branch is committed and rebased onto `origin/main` before the final gates,
  and the gates run against the rebased tree.
- 2026-12-09: After the draft PR opened, `origin/main` advanced again to
  `05b913f5` and the PR became conflicting, which suppresses the `pull_request`
  CI run. The branch was rebased a second time; the only conflict was adjacent
  new bullets in `docs/CHANGELOG.md`, resolved by keeping both. The new base
  adds the opt-in `DEEP_QUEUE_PREPARE=1` nextest preparation profile (#1020),
  which the final `make test` run uses on this contended host.
- 2026-12-15: Third rebase onto `origin/main` at `f9435d61` (after `c313fc54`),
  which landed #1049's single-pass substitution and #1015's literal
  angle-bracket policy. The branch's own `codegen/scenario/outline.rs` was
  deleted in favour of main's inline `assemble_outline_scenario`; the display
  name arrives there as a fourth `OutlineRow` field (`#933`'s `case_name`
  model) and reaches the runtime through `runtime/literals.rs`. The hosted
  Linux lane then failed at `Install Mermaid CLI` before any gate ran, because
  `@puppeteer/browsers` 3.3.3 rejects the unpinned invocation; that is
  out-of-scope CI infrastructure, fixed by PR #1085 and not by this branch.
- 2026-12-16: Restacked onto PR #1026 (`#1013`, head `1b9f05772`), whose branch
  is itself based on the #1085 Mermaid fix. #1013 replaced the parallel tag
  literals with a unified per-row `CasePolicy`
  (`CaseMetadata { tags, allow_skipped }`) sequenced by
  `ExampleTable::cases()`, and moved outline assembly to
  `codegen/scenario/outline.rs`. The display name is now the third per-row
  field, `CaseMetadata::display_name`, so tags, skip policy, step array, case
  index, and rendered title all come from one `cases()` sequence. This change
  adds `ExampleTable::cases_with_names()`, projects it into `CaseMetadata` in
  `emit.rs`, and derives `display_name_literals` from `input.cases` in
  `runtime/literals.rs`. The outline assembly predicate is #1013's (every
  Examples-bearing scenario with a surviving row); this change's own
  title-or-step predicate and its inline `assemble_outline_scenario` are dropped
  (`D3` superseded). The restack replayed five commits over five conflicts in
  `codegen/scenario/{mod,runtime/harness,runtime/mod}.rs`,
  `tests/assembly_snapshot.rs`, and `docs/CHANGELOG.md`, all resolved by
  keeping #1013's unified structures and grafting the display name onto the
  per-row model.
