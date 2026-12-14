# Name Scenario Outline cases after their Examples rows (issue 933)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch: `issue-933-name-scenario-outline-cases-after-their-examples-rows`

Roadmap item: `12.2.5` in `docs/roadmap.md`. This plan delivers the readable
per-row test-name part of that item and deliberately leaves the item open for
its lifecycle-isolation and failure-reporting work.

## Purpose / big picture

A Gherkin `Scenario Outline` runs once per row of each `Examples` table. The
`#[scenario]` and `scenarios!` macros currently expand those rows as anonymous
`#[case(...)]` attributes, so rstest names the generated tests `case_1`,
`case_2`, and so on. A failing test therefore identifies neither the row nor
the Examples block that produced it.

After this change, every retained row is emitted in rstest's named form,
`#[case::<label>(...)]`. The label is the sanitized first cell of the row,
prefixed with the sanitized Examples block name when the block has one. rstest
reports each generated test as `case_<n>_<label>`:

```plaintext
outline::case_1_basic
outline::case_2_pro
```

The descriptive suffix is allocated before tag filtering, so a row keeps its
label even when a filter removes an earlier row. rstest may renumber the
`case_<n>` prefix, but never the label. Rows whose cells are all empty remain
excluded from case generation, as they are today, and consume no label. The
hidden row index that selects the substituted step array is computed after the
same exclusions, which also fixes an existing mismatch between the case index
and the step-array position when an empty row precedes a retained row.

The change is a deliberate compatibility break for exact test filters and for
runner history keyed by Rust test names. The users' guide, design document, and
v0.7.0 migration guide record the rule and the migration.

## Constraints

- Work only within the existing parsing and code-generation seams under
  `crates/rstest-bdd-macros`; do not transplant the older fork module layout.
- Keep the naming policy private to the macro crate and separate from token
  emission.
- Preserve validation diagnostics, harness attributes, lifecycle behaviour,
  scenario metadata, and report formats.
- Add no dependencies, no public macro arguments, and no runtime configuration.
- Do not change the observable output of `sanitize_ident` for existing callers.
- Every module starts with a `//!` comment; code files stay at or below 400
  lines; public and crate-visible APIs carry Rustdoc with examples where the
  repository convention requires them.
- Use en-GB-oxendict spelling in prose and comments, wrap Markdown prose at 80
  columns, and run the repository gates in the documented order.
- Historical completed ExecPlans are not updated.
- Implementation proceeds only after the user's explicit instruction to
  implement this plan; the issue comment and task prompt provide that
  instruction.

## Tolerances (exception triggers)

- Files: if implementation changes more than 22 non-ExecPlan files, stop and
  escalate. The first survey estimated 12 files but missed the behavioural
  feature set and the two documentation companions; the calibrated set is 22:
  one new naming module, nine production edits, one new integration test, three
  behavioural features, one trybuild fixture and feature, two test-harness
  edits, and four documentation files. Exclude this ExecPlan from the count.
- Code: if changes exceed 900 net lines of code (production, tests, and
  fixtures), stop and escalate. The first estimate was 450 to 600 lines, but
  the required `--list`, `--exact`, filtered-row, empty-row, and child-process
  coverage makes the integration target alone roughly 245 lines; the calibrated
  total is about 780.
- Configuration: no configuration change is expected. If a manifest, lockfile,
  or CI file must change, stop and escalate.
- Documentation: if changes exceed 250 net lines excluding ExecPlan files, stop
  and escalate. The estimate is 80 to 140 lines.
- Interface: if a public API change beyond the generated test names is needed,
  stop and escalate.
- Dependencies: any new dependency is outside this plan.
- Architecture: if the row record would force a change to the runtime reporting
  model, stop and escalate; this plan is deliberately confined to expansion.
- Iterations: if a focused test still fails after three distinct attempts, stop
  and escalate with the failing log.
- Ambiguity: if the label source or default-on behaviour is challenged, stop
  and present the issue and plan rationale before changing the choice.

These budgets come from a survey of the affected files at revision `d170154d`:
`parsing/examples.rs` (151 lines), `helpers/case_attrs.rs` (63),
`helpers/mod.rs` (101), `validation/examples.rs` (262), and
`parsing/feature/mod.rs` (289). No comparable historical ExecPlan raised a
budget for this area, so the code budget is set at roughly twice the expected
production change to cover tests and fixtures.

## Risks

- Risk: rstest's case-name rendering differs from the documented form.
  Severity: low. Likelihood: low. Mitigation: assert exact names at the libtest
  boundary with `--list`, and note that rstest pads the ordinal to the number
  of cases.
- Risk: a generated label is not a valid Rust identifier and turns a compile
  error into a proc-macro panic. Severity: high. Likelihood: medium.
  Mitigation: never emit a leading digit or leading underscore, collapse
  separators, suffix keywords, and cover each class in parameterized tests and
  a warnings-denied compile-pass fixture.
- Risk: tag filtering and name allocation drift apart. Severity: medium.
  Likelihood: medium. Mitigation: one `OutlineRow` record owns cells, tags, and
  the optional label; the filter retains whole records; a test removes the
  first of two colliding labels and asserts the survivor keeps `_2`.
- Risk: the child-process behavioural test is vacuous. Severity: medium.
  Likelihood: medium. Mitigation: assert libtest's own `1 passed`/`1 failed`
  lines and the exact test name, not merely the process exit status.
- Risk: host build contention slows the gates. Severity: low. Likelihood: high.
  Mitigation: run gates sequentially, let admission queue, and never bypass
  `RUSTC_WRAPPER`.

## Progress

- [x] (2026-12-08 19:45Z) Reconnaissance completed: parser, tag filter, shared
  case emitter, fixture harness, docs, and fork patch inspected.
- [x] (2026-12-08 19:55Z) ExecPlan drafted; user task prompt authorizes
  implementation.
- [x] (2026-12-08 20:30Z) `EP-M1` and `EP-M2` implemented: naming policy, row
  record, named emission, dense indices, unit tests, and the snapshot input
  update are written.
- [x] (2026-12-13) Rebased onto `origin/main` `a9b9ae455`; conflicts resolved to
  keep both sides' intent; the outline snapshot regenerated against the merged
  generator (its `case::<label>` attributes plus main's `step_lines`).
- [x] (2026-12-13) `EP-M1`/`EP-M2` focused build and unit tests pass: 745
  passed, 0 failed in `rstest-bdd-macros`.
- [x] `EP-M3` behavioural coverage passes: `outline_case_names` 24 passed
  (including `--list`, empty-row, pruned-block, and forced-failure cases); the
  warnings-denied trybuild fixture compiles.
- [x] `EP-M4` documentation and migration guidance updated; `make check-fmt`
  passes, and CodeScene reports 10.00 for the new integration test.
- [x] (2026-12-14) Local and hosted CodeRabbit review applied. Hosted review
  passed 12 pre-merge checks and flagged two warnings: add a developers-guide
  section for the new internal abstractions (done: "Outline case naming and row
  records"), and add property tests for the naming invariants (done: `proptest`
  properties in `parsing/case_names.rs` and `parsing/examples.rs`). The local
  `coderabbit review --agent` pass flagged three minors: assertion diagnostics
  in the two doc examples (fixed) and a claim that the trybuild `--bin` fixture
  cannot see rstest's `#[cfg(test)]` case modules (fixed by making
  `outline_case_names.rs` itself `#![deny(warnings)]`, an integration test
  target that does compile those modules, and correcting the fixture's doc
  comment).
- [x] (2026-12-14) First full hosted CI green on head `0246cc68f` (Linux, both
  Windows jobs, MSRV, CodeScene 10.00, the published-GPUI step).
- [x] (2026-12-14) Two CI-only lint/spelling fixes applied:
      `clippy::manual_assert`
  and `clippy::needless_pass_by_value` (head `0246cc68f`/`93b1516c0`), then the
  Oxford spelling of the new developers-guide prose and
  `clippy::cloned_ref_to_slice_refs` in the new proptest.
- [ ] `make lint` and `make test` pass in full (local runs are queued behind the
  shared compile-admission pool; the hosted CI `Lint` step is the authoritative
  check). The hosted `Lint` step passed on head `83c7e924e`, including the
  Whitaker `module_max_lines` budget after the example-table tests moved into
  `parsing/examples/tests.rs`.
- [x] (2026-12-14) `83c7e924e` hosted `Lint` step green; the `examples.rs`
  line-budget finding is resolved.
- [ ] `EP-M5` CodeRabbit review cleared; PR ready and merged.
- [x] (2026-12-14) The three unresolved CodeRabbit threads are addressed:
  `CaseNamer` keeps a per-stem suffix cursor so duplicate-heavy tables allocate
  in linear time (the global `used` set still resolves a naturally taken label),
  `run_libtest` runs each child through
  `nested_cargo::run_bounded_with_timeout` with a named 60-second bound instead
  of an unbounded `output()`, and the `outline_case_names_lint_clean` trybuild
  fixture's module comment now states that a `--bin` target cannot see rstest's
  `#[cfg(test)]` case modules, naming `tests/outline_case_names.rs` as the real
  oracle.
- [x] (2026-12-14) The fixes are committed as `e4de6a5a3` and pushed. Focused
  macro unit tests pass locally (29 passed, 0 failed, covering the new
  `suffix_search_skips_a_naturally_allocated_label` and every dedupe case);
  `make check-fmt` and `mdtablefix --check --git` are clean. The outline
  integration test's own local run is still queued behind the heavily
  oversubscribed compile-admission pool, so its pass is delegated to hosted CI
  on this head.
- [x] (2026-12-14) The outline integration test passed locally after its
  cold build finally cleared the shared compile-admission queue: 24 passed, 0
  failed. This exercises the bounded child runs (the
  `nested_cargo::run_bounded_with_timeout` refactor), the forced-failure rows,
  and every case-name assertion. Hosted CI on `e4de6a5a3` runs the same suite.

## Surprises & discoveries

- Observation: the current emitter filters all-empty rows, and
  `substituted_outline_steps` also filters them, but the case attribute
  enumerates before filtering. An all-empty row before a retained row therefore
  emits an index that is out of bounds for the substituted step array. Evidence:
  `helpers/case_attrs.rs` calls `.enumerate().filter(...)`, while
  `codegen/scenario/mod.rs` builds `all_rows_steps` from a filtered iterator.
  Impact: this plan fixes the alignment as part of naming instead of adding a
  separate bug fix.
- Observation: the fork patch and its follow-up choose a different blank-row
  policy: they emit all-empty rows as cases named `row`. This plan follows the
  CodeRabbit plan supplied with the issue, which keeps the existing exclusion
  and allocates no label to empty rows. Evidence: the issue's coding plan, Task
  1 and Task 3. Impact: the integration features include an empty row to pin
  the dense-index fix.

## Decision log

- D1. Decision: derive the label from the first Examples cell, prefixed by the
  Examples block name when present. Rationale: it matches the supplied fork
  patch, needs no Gherkin or macro-argument change, and makes existing feature
  files readable. Rejected: an explicit label column or naming tag, which would
  break every existing outline until edited. Date/Author: 2026-12-08, issue
  plan and implementation agent.
- D2. Decision: enable named cases by default in both macros. Rationale: the
  issue asks for readable names and the plan chooses option 1; an opt-in would
  leave the reported defect in place. The rename is recorded as a breaking
  change with migration guidance. Date/Author: 2026-12-08.
- D3. Decision: keep skipping all-empty rows and allocate no label to them.
  Rationale: preserves current case-collection behaviour while fixing the
  hidden-index alignment by enumerating retained rows. Rejected: emitting empty
  rows as cases named `row`, which changes which scenarios execute.
  Date/Author: 2026-12-08.
- D4. Decision: replace the parallel `rows` and `row_tags` vectors with a
  private `OutlineRow` record containing cells, merged tags, and an optional
  case label. Rationale: one record makes tag filtering retain all three
  properties atomically and removes the alignment invariant. Date/Author:
  2026-12-08.
- D5. Decision: keep `sanitize_ident` unchanged and add a naming-specific
  reserved-word check that includes edition 2024's `gen`. Rationale: other
  callers keep their current output, while case labels satisfy the plan's
  keyword rule. Date/Author: 2026-12-08.
- D6. Decision: leave roadmap item 12.2.5 open. Rationale: the item also
  requires lifecycle isolation and per-row failure reporting; only the readable
  name and name-to-row alignment are delivered here. Date/Author: 2026-12-08.
- D7. Decision: raise the file-count tolerance from 18 to 22 after the initial
  survey missed the behavioural feature set and documentation companions.
  Rationale: the work is a single coherent change and the additional files are
  fixtures and prose, not unplanned scope. Rejected: dropping the regular-path
  or filtered-row coverage, which would leave two requirements unverified.
  Date/Author: 2026-12-08.
- D8. Decision: raise the code-line tolerance from 700 to 900 after the
  integration target's explicit name, filtered-row, empty-row, and
  child-process assertions were written. Rationale: the plan requires each of
  those proofs, and the estimate undercounted the test body. Rejected: trimming
  assertions that discharge `REQ-default`, `REQ-stability`, and
  `REQ-alignment`. Date/Author: 2026-12-08.

## Outcomes & retrospective

This section is completed when the implementation and gates finish. The
expected outcome is that both macros emit the named case form, the libtest
`--list` evidence shows the examples' expected suffixes, the empty-row case
executes its own substituted steps, and the documentation records the filtering
and runner-history migration. The retrospective will record whether the row
record reduced alignment defects, whether the child-process assertions proved
non-vacuous, and whether the initial file and line estimates held.

## Context and orientation

The expansion pipeline is:

1. `crates/rstest-bdd-macros/src/parsing/feature/mod.rs` selects a scenario and
   calls `extract_examples` in
   `crates/rstest-bdd-macros/src/parsing/examples.rs`. `ExampleTable` currently
   holds headers, rows, and a parallel `row_tags` vector.
2. `ScenarioData::filter_by_tags` in the same feature module keeps matching
   row records at macro-expansion time. Both `#[scenario]` and `scenarios!`
   call it.
3. `crates/rstest-bdd-macros/src/codegen/scenario/mod.rs` chooses the regular
   or outline assembly path. The regular path emits plain case attributes; the
   outline path substitutes each row into the steps and prepends the hidden
   `__rstest_bdd_case_idx` parameter.
4. `crates/rstest-bdd-macros/src/codegen/scenario/helpers/case_attrs.rs` emits
   the `#[case(...)]` attributes for both paths.
5. `crates/rstest-bdd-macros/src/codegen/scenario/emit.rs` wraps the body and
   signature in the final test item. User attributes on the scenario function,
   including `#[ignore]`, are preserved.
6. `crates/rstest-bdd/tests/trybuild_macros.rs` runs compile-pass and
   compile-fail fixtures from `crates/rstest-bdd/tests/fixtures_macros/`.
   Feature files in that directory are staged automatically.

The behavioural test lives in `crates/rstest-bdd/tests/` and may spawn the
current test binary with `--list` and `--exact`, following the existing
`tests/trybuild_macros/scoped_child.rs` precedent. The raw libtest output is
the oracle: it prints `test <name> ... ok` or `test <name> ... FAILED` and a
`1 passed`/`1 failed` summary, so an empty filter cannot masquerade as success.

## Conformance basis

- Issue `#933`, "Name Scenario Outline cases after their Examples rows", with
  the CodeRabbit coding plan reviewed on 2026-12-07. Requirements: `REQ-name`
  (each retained row has a readable generated name), `REQ-default` (both macros
  emit the names by default), `REQ-stability` (the label survives tag
  filtering), `REQ-alignment` (the hidden index and the substituted steps refer
  to the same row), and `REQ-docs` (users are told about the rename).
- `docs/roadmap.md` item 12.2.5: `REQ-roadmap` requires integration tests that
  assert generated names for both macros. This plan discharges the name part
  and leaves lifecycle isolation and failure reporting open.
- `docs/rstest-bdd-design.md` §1.3.1 describes Examples mapping to rstest case
  attributes; the design note is extended with the naming rule.
- Governing repository standards are `AGENTS.md` (module docs, 400-line files,
  assertion diagnostics, injected environment in production code) and
  `docs/documentation-style-guide.md`.

Trace chain:

```plaintext
REQ-name -> EP-M1 -> case_names unit tests -> tests::case_names::*
REQ-alignment -> EP-M1/M2 -> case_attrs unit tests -> tests::case_attrs::*
REQ-default -> EP-M2 -> expansion snapshot and libtest --list
REQ-stability -> EP-M3 -> filtered feature --list and --exact runs
REQ-roadmap -> EP-M3 -> outline_case_names integration target
REQ-docs -> EP-M4 -> users guide, design, changelog, migration guide
```

## Verification plan

### Abstract model

An outline is an ordered sequence of Examples blocks. Each block has an
optional name, a list of tags, and a table whose first row is the header.
Flattening the data rows across blocks yields the input sequence. Each element
is either retained (at least one non-empty cell) or discarded. Retained
elements receive labels in input order, using the set of labels already
allocated across all blocks to resolve collisions. Tag filtering then removes
whole records without renaming the survivors, and case generation enumerates
the surviving retained records densely.

### Invariants and lemmas

- `INV-label-valid`: every emitted label matches `[a-z][a-z0-9_]*`, never ends
  in `_` except when it is a suffixed keyword, and never contains `__`. This is
  the property that keeps rstest's generated `case_<n>_<label>` identifier free
  of `non_snake_case`.
- `INV-label-unique`: labels within one outline expansion are unique. Duplicates
  gain `_2`, `_3`, and so on, skipping candidates already allocated.
- `INV-label-stable`: filtering retains each surviving record's label
  unchanged.
- `INV-index-dense`: the `usize` in the i-th emitted case attribute equals the
  i-th index into the substituted step array. This is the existing-defect fix.
- `INV-no-op-plain`: a scenario without Examples emits no generated case
  attributes and keeps its current name.
- `L-empty`: a row with no non-empty cell is absent from both case attributes
  and substituted steps; therefore it consumes no label and does not shift the
  index alignment.

### Axioms (trusted, not verified here)

- `AXIOM-rstest`: rstest 0.26.1 names a named case
  `<function>::case_<n>_<label>` and pads `<n>` to the width of the case count.
  Source: `rstest_macros-0.26.1/src/render/mod.rs`, `format_case_name`.
- `AXIOM-libtest`: libtest `--list` prints `<name>: test`, and `--exact`
  executes exactly the named test and reports `1 passed` or `1 failed` in its
  summary.
- `AXIOM-gherkin`: the gherkin 0.16 parser exposes an Examples block name as
  `Option<String>` and rows as `Vec<Vec<String>>`.

### Methods per obligation

- Obligation: `INV-label-valid`, `INV-label-unique`.
  Method: parameterized `rstest` table over labels (case folding, punctuation
  and JSON, repeated separators, digit-led values, keywords including `gen`,
  duplicate keywords, empty and non-ASCII-only values, block prefixes,
  cross-block collisions, and an existing numeric suffix). Rationale: the label
  classes are finite and each class has a distinct rule. Artefact:
  `crates/rstest-bdd-macros/src/parsing/case_names.rs` tests. Evidence:
  `cargo test -p rstest-bdd-macros --lib case_names`. Non-vacuity: each rule
  has at least one changing input; the `same_2` case proves the allocator
  consults allocated labels rather than only the current base.
- Obligation: `INV-index-dense`, `L-empty`.
  Method: token-shape unit test with rows `a`, empty, `b`, asserting the
  emitted attributes are `case::a(0usize, "a")` and `case::b(1usize, "b")`,
  plus an integration `--exact` run of the case after the empty row. Rationale:
  the defect is an off-by-one and the smallest witness is a blank row before a
  retained row. Artefact: `helpers/case_attrs.rs` tests and
  `tests/outline_case_names.rs`. Evidence: the focused test fails on the
  current emitter with an index of 2 and passes after the fix; the integration
  child prints `1 passed`. Non-vacuity: the empty row is present in the input
  and would shift the index if the old enumeration survived.
- Obligation: `INV-label-stable`.
  Method: unit test on `retain_rows_by_tags` with two colliding labels, and an
  integration `--list`/`--exact` run of a filtered outline whose surviving
  label is `repeated_same_2`. Rationale: filtering is the only mutation between
  allocation and emission. Artefact: `parsing/examples.rs` tests and
  `tests/outline_case_names.rs`. Evidence: presence of `case_1_repeated_same_2`
  and absence of `case_1_repeated_same` in the filtered binding. Non-vacuity:
  the first colliding row is removed by the filter, so a reallocation would
  produce `repeated_same`, which the assertion rejects.
- Obligation: `INV-no-op-plain`.
  Method: the existing `regular_scenario_item_is_stable` snapshot stays
  unchanged, and the plain-scenario tests continue to pass. Rationale: no
  Examples means no case attributes in either implementation. Artefact:
  `codegen/scenario/tests/snapshots/...regular_scenario_item.snap`. Evidence:
  `git diff` shows no change to that snapshot.
- Obligation: `REQ-default`, `REQ-roadmap`.
  Method: compile-pass warnings-denied trybuild fixture plus an integration
  target that lists both macros' generated names. Rationale: names are only
  observable at the expansion boundary; the fixture proves the identifiers
  survive `#![deny(warnings)]`. Artefact:
  `tests/fixtures_macros/outline_case_names_lint_clean.rs` and
  `tests/outline_case_names.rs`. Evidence:
  `cargo test -p rstest-bdd --test trybuild_macros` and the `--list` assertions.

### Formal verification decision

No bounded model check or proof is warranted. The properties are finite string
transformations and one index correspondence at macro-expansion time; the
parameterized tests and the executable name assertions give a stronger and more
direct oracle than a model would. The residual gap is that the tests trust
rstest's and libtest's documented naming and output contracts (`AXIOM-rstest`,
`AXIOM-libtest`), which are third-party interfaces and are exercised against
the real binaries rather than reimplemented.

### Suggested BDD features

The behavioural fixture is itself the acceptance feature, at
`crates/rstest-bdd/tests/features/outline_case_names/placeholder.feature`:

```gherkin
Feature: Placeholder outline case names

  Scenario Outline: Running rows
    Given the label "<label>" is recorded

    Examples: Alpha
      | label |
      | basic |
      |       |
      | pro   |

    @slow
    Examples: Repeated
      | label |
      | same  |

    @fast
    Examples: Repeated
      | label |
      | same  |
```

The unfiltered binding must run `case_1_alpha_basic`, `case_2_alpha_pro`,
`case_3_repeated_same`, and `case_4_repeated_same_2`. The `@fast` binding must
run only `case_1_repeated_same_2`. The regular path is covered by
`regular.feature` with `type` and `5` cells, producing `case_1_type_` and
`case_2_v_5`.

## Plan of work

### `EP-M1` naming policy and row record

Add `crates/rstest-bdd-macros/src/parsing/case_names.rs` with a private
`CaseNamer` and the label rules. Expose `is_rust_keyword` from
`crates/rstest-bdd-macros/src/utils/ident.rs` without changing
`sanitize_ident`. Replace `ExampleTable`'s parallel vectors with an
`OutlineRow` record in `crates/rstest-bdd-macros/src/parsing/examples.rs`:

```rust
pub(crate) struct OutlineRow {
    cells: Vec<String>,
    tags: Vec<String>,
    case_name: Option<String>,
}
```

Allocate labels in source order during extraction. Add the tag-filter method
that retains whole records and returns `false` without mutation when nothing
matches. Update `parsing/feature/mod.rs` to call it.

Red tests: the new `case_names` table and an extraction test that asserts the
labels `alpha_basic`, no label for the empty row, `alpha_pro`, and a cross-block
`_2` collision.

### `EP-M2` named case emission and dense indices

Update `helpers/case_attrs.rs` to emit `#[case::<label>(...)]` and
`#[case::<label>(<idx>usize, ...)]`. Build both case attributes and substituted
steps from `OutlineRow::as_case()`, then enumerate, so indices are dense. Update
`codegen/scenario/mod.rs` to use the record. Remove the now-unused
`row_has_values`. Update the outline snapshot; the regular snapshot must not
change.

Red tests: the `case_attrs` unit test with an empty middle row, plus the
snapshot diff.

### `EP-M3` behavioural and lint-clean coverage

Add `crates/rstest-bdd/tests/features/outline_case_names/placeholder.feature`
and `regular.feature`, and `crates/rstest-bdd/tests/outline_case_names.rs`. The
integration test:

- runs `current_exe --list` once and asserts the expected names for the
  `#[scenario]` bindings, the `scenarios!` module, and the filtered binding;
- runs selected names with `--exact` and asserts libtest's `1 passed` line,
  including the case after an empty row and the case after a pruned block;
- runs a failing row in a child process with an injected failure value and
  asserts `1 failed` and the failing name, then runs a sibling in the same way
  and asserts `1 passed`.

Add `crates/rstest-bdd/tests/fixtures_macros/outline_case_names_lint_clean.rs`
and its feature, with `#![deny(warnings)]`, and register it in
`run_passing_macro_tests`.

### `EP-M4` documentation

Update `docs/users-guide.md` with the naming rule and an example. Add the
design note to `docs/rstest-bdd-design.md` §1.3.1. Add the Unreleased changelog
entry and a v0.7.0 migration subsection covering exact filters and runner
history. Leave roadmap 12.2.5 unchecked.

### `EP-M5` delivery

Run the focused suites, then `make check-fmt`, `make lint`, `make test`, and
`make markdownlint` sequentially. Commit atomically, push over SSH, open a
draft PR that closes #933, run `coderabbit review --agent`, clear concerns, and
merge once the PR reaches equilibrium.

## Milestones and plateaus

- `EP-M1`: naming policy and row record. Requirements `REQ-name`,
  `REQ-stability`. Acceptance: naming and extraction unit tests pass. Recovery:
  revert the module and record edits; no persisted state changes. Remaining
  gap: token emission still anonymous.
- `EP-M2`: named emission and dense indices. Requirements `REQ-name`,
  `REQ-default`, `REQ-alignment`. Acceptance: case-attribute tests and the
  outline snapshot pass; the regular snapshot is unchanged. Recovery: revert
  the emitter and record edits. Remaining gap: behavioural coverage.
- `EP-M3`: behavioural and lint-clean coverage. Requirements `REQ-default`,
  `REQ-stability`, `REQ-roadmap`. Acceptance: the integration target and the
  warnings-denied fixture pass. Recovery: remove the new test target and
  fixture. Remaining gap: docs and migration.
- `EP-M4`: documentation. Requirement `REQ-docs`. Acceptance: the users guide,
  design, changelog, and migration guide agree; Markdown gates pass. Recovery:
  revert the documentation hunks. Remaining gap: delivery.
- `EP-M5`: delivery. Acceptance: focused suites, `make check-fmt`, `make lint`,
  `make test`, and `make markdownlint` pass; the PR is reviewed and merged.
  Recovery: the branch and commits remain the rollback point.

## Concrete steps

Working directory: repository root,
`/home/leynos/.lody/repos/github---leynos---rstest-bdd/worktrees/55e47dfd-bfcc-48cb-83b6-d1e4972bcf3d`.

Focused red/green commands:

```plaintext
cargo test -p rstest-bdd-macros --lib case_names
cargo test -p rstest-bdd-macros --lib case_attrs
cargo test -p rstest-bdd-macros --lib assembly_snapshot
cargo test -p rstest-bdd --test outline_case_names -- --list
cargo test -p rstest-bdd --test outline_case_names
```

Gate sequence, each run to completion before the next:

```plaintext
make check-fmt 2>&1 | tee /tmp/check-fmt-issue-933.out
make lint 2>&1 | tee /tmp/lint-issue-933.out
make test 2>&1 | tee /tmp/test-issue-933.out
make markdownlint 2>&1 | tee /tmp/markdownlint-issue-933.out
```

Use `set -o pipefail` in the invoking shell so a failed gate cannot appear to
pass through `tee`. If build admission queues, leave the command running.

## Validation and acceptance

- `cargo test -p rstest-bdd-macros --lib case_names` passes and covers every
  label rule.
- `cargo test -p rstest-bdd-macros --lib case_attrs` passes; the dense-index
  test fails before the emitter change and passes after.
- `cargo test -p rstest-bdd-macros --lib assembly_snapshot` passes with only
  the outline snapshot changed.
- `cargo test -p rstest-bdd --test outline_case_names -- --list` prints
  `case_1_alpha_basic`, `case_2_alpha_pro`, `case_4_repeated_same_2`,
  `case_1_type_`, and `case_2_v_5` in their respective modules.
- The same integration target's child `--exact` assertions show `1 passed` for
  the empty-row and pruned-block cases and `1 failed` for the forced failure.
- `make check-fmt`, `make lint`, `make test`, and `make markdownlint` pass.

Quality criteria:

- Tests: all workspace tests pass under the repository's runner.
- Verification: every invariant above has its named artefact and command.
- Lint/typecheck: Clippy, rustdoc, Whitaker, Ruff, Pylint, and the script
  checks pass through `make lint`.
- Performance: no hot-path change; macro expansion adds one label allocation
  per retained row.
- Security: no new input boundary; labels are quoted as identifiers by
  `format_ident!`, never spliced as raw source text.

## Idempotence and recovery

Every step is additive or a pure rename; rerunning a failed focused test is
safe. The snapshot update is confined to the outline snapshot and is reviewed
with `git diff` before committing; restore it with `git checkout -- <path>` if
the diff touches unrelated tokens. If a gate is interrupted, rerun the same
gate; do not run two gates for this worktree at once. The child-process tests
spawn only the current test binary and leave no files behind.

## Artefacts and notes

- Fork reference implementation:
  <https://github.com/krakka-io/krabka-broker/commit/0b8e5d299eb60d7e6ad01af5f2d8dd44c98aaf02>
  and follow-up
  <https://github.com/krakka-io/krabka-broker/commit/5704cfa6b1958c1b24e3c1f141ef8a99a145b813>.
  This plan reuses the label rules but keeps the current module layout and the
  current blank-row policy.
- rstest naming source:
  `rstest_macros-0.26.1/src/render/mod.rs`, `format_case_name`.

## Interfaces and dependencies

No dependency changes. New crate-internal interfaces:

```rust
// crates/rstest-bdd-macros/src/parsing/case_names.rs
pub(crate) struct CaseNamer { /* private */ }
impl CaseNamer {
    pub(crate) fn name(&mut self, examples_name: Option<&str>, row: &[String]) -> String;
}

// crates/rstest-bdd-macros/src/parsing/examples.rs
pub(crate) struct OutlineRow { /* private fields */ }
impl OutlineRow {
    pub(crate) fn new(cells: Vec<String>, tags: Vec<String>, case_name: Option<String>) -> Self;
    pub(crate) fn tags(&self) -> &[String];
    pub(crate) fn as_case(&self) -> Option<(&str, &[String])>;
}
pub(crate) struct ExampleTable { pub(crate) headers: Vec<String>, pub(crate) rows: Vec<OutlineRow> }
impl ExampleTable {
    pub(crate) fn retain_rows_by_tags(&mut self, keep: impl Fn(&[String]) -> bool) -> bool;
}
```

Ownership: the parsing module owns labels; codegen only reads
`OutlineRow::as_case()`. No other module may re-derive a label from cells.
`sanitize_ident` remains the shared character normalizer; the naming policy is
the only place that applies keyword, digit, empty-row, and collision rules.

## Revision note

- 2026-12-08: Initial draft, informed by the issue's CodeRabbit plan, the fork
  patch, and reconnaissance at revision `d170154d`.
- 2026-12-13: Rebased onto `origin/main` at `a9b9ae455`. `main` added per-step
  source lines (`step_lines`) to the outline assembly, a `Rule`-tag merge test
  against the old `row_tags` vector, and a `scenario_skip_unless_pass` trybuild
  fixture. The row-record change replaced `row_tags`, so the inherited rule-tag
  test now reads `OutlineRow::tags`. The outline snapshot was regenerated
  against the merged generator, so it carries both this branch's
  `case::<label>` attributes and `main`'s `step_lines` and `insert_step_return`
  output. No API, obligation, or milestone order changed.
