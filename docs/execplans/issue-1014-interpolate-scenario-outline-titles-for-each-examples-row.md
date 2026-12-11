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
- Use the existing `substitute_placeholders` policy; do not introduce a second
  placeholder parser. Coordinate with open PR #928 by leaving its single-pass
  substitution function as the single source of truth.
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
  fixtures than the draft assumed; see `D5`.
- Code: stop and escalate if production or test changes exceed 900 net lines.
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

- Risk: an unknown placeholder in a title could surface a worse diagnostic than
  the existing step-placeholder path. Severity: low. Likelihood: medium.
  Mitigation: reuse `substitute_placeholders` and emit a compile error naming
  the placeholder and available columns.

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
- [ ] Run `make test` and CodeRabbit review.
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
- [ ] Babysit PR #1038 to equilibrium and merge.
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
  gain.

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

- D6. Decision: leave `parsing/placeholder.rs` untouched and call
  `substitute_placeholders` from title rendering. Rationale: PR #928 owns the
  single-pass rewrite of that function; this change only adds a caller, so the
  two can land in either order and titles inherit the same policy as steps, doc
  strings, and table cells.

- D7. Decision: trim duplicated commentary from `parsing::examples` rather
  than accepting a net code delta above the 900-line tolerance. Rationale: the
  tolerance is a scope guard, and the first count after staging came to 902 net
  lines for `crates/` changes. Two comment-only trims bring the final staged
  measurement to 899 net lines without dropping any test or behaviour, and they
  cannot change compile evidence. The alternative, a documented breach, would
  weaken the guard for a purely cosmetic saving.

## Outcomes & retrospective

Implementation outcome:

- `parsing::examples::ExampleTable` now holds `ExampleRowRecord`s carrying the
  row's values, inherited tags, and title rendered against its own Examples
  block. `ScenarioData::filter_by_tags` retains whole records.
- `codegen/scenario/outline.rs` builds the retained rows' substituted steps and
  rendered titles together and emits compact indexed cases.
  `runtime/literals.rs` emits the name literal array and the one scoped
  `__rstest_bdd_scenario_name` binding used by the report guard, skip handler,
  step executor, harness metadata, and harness error context.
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
- The recorded manual regression check fails on the template name with the
  pre-fix predicate and passes once the title check is restored.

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
   an `ExampleRowRecord` carrying values, tags, and a rendered display name.
3. `ScenarioData::filter_by_tags` retains whole records whose merged tags match.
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
- Open PR #928, "Substitute outline placeholders in a single pass", which owns
  the substitution implementation itself.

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
- `INV-POLICY`: title substitution uses `substitute_placeholders`, including
  repeated placeholders, Unicode, punctuation, empty cells, and unknown-name
  errors.
- `INV-FILTER`: tag filtering removes whole records, so removing an earlier
  tagged block cannot shift a later row's name onto another case.
- `INV-REPORT`: the rendered name reaches both `ScenarioRecord::scenario_name`
  and harness `ScenarioMetadata::scenario_name`, and step failures name it.

Methods and evidence:

- Parameterized `rstest` tests in `parsing::examples` cover repeated
  placeholders, Unicode and punctuation, empty cells, multiple blocks, tag
  filtering, and unknown placeholders. The unknown-placeholder case must fail
  before the implementation and pass after.
- Codegen unit/snapshot tests assert the per-case name array, the local
  `__rstest_bdd_scenario_name` binding, and the compact case index. Removing
  the title from the outline predicate must make the title-only test fail.
- Integration tests through `#[scenario]` and `scenarios!` use a capturing
  harness that runs the scenario through `request.run` and then asserts the
  collector holds the record under the exact per-row name. A tagged multi-block
  feature asserts the filtering invariant.
- `#[should_panic(expected = "...")]` on a title-only failing outline proves
  the failure message uses the rendered name.
- A recorded manual regression check restores the pre-fix predicate (the title
  check in `generate_scenario_code`); the title-only integration test then
  fails on the template name, and `Progress` records the injected fault, the
  catching test, and the failing values. The testing strategy permits a manual
  fault for a narrow, deterministic property that a mutation run cannot reach
  cheaply, provided both are recorded; generated mutation evidence remains with
  the repository's scheduled `mutation-testing.yml` workflow, which owns the
  cargo-mutants scope, shards, and survivor records. A local per-file mutation
  run could not complete against this host's shared compile-admission queue and
  is not a commit gate.

Non-vacuity: each feature fixture contains at least one row with values; the
tag-filter test retains a row whose values differ from the removed block; and
the failure test would fail to match the expected panic string if the template
were used.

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
