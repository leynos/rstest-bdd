# Follow up Rule support with scoped Rule Background execution

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE — merged to `main` as `411f1e6ea` on 2026-12-13.

Branch:
`issue-1016-follow-up-rule-support-with-scoped-rule-background-execution`

Roadmap item: none. The work closes issue
[#1016](https://github.com/leynos/rstest-bdd/issues/1016) and follows
[#932](https://github.com/leynos/rstest-bdd/issues/932).

## Purpose / big picture

Gherkin permits a `Background:` at both Feature and Rule scope. The Cucumber
reference states that a Rule-level background is supported and that a Feature
or Rule may own one background. The Pickle compiler therefore composes both:
for a rule-owned case it emits the Feature background steps followed by the
owning Rule's background steps before the case's own steps.

Issue #932 made rule-owned scenarios selectable. This follow-up proves and
hardens the runtime promise that discovery alone does not deliver: every
selected rule-owned scenario, and every selected Examples row of a rule-owned
outline, executes

1. the Feature background once for that case,
2. the owning Rule's background once for that case,
3. the case's own steps in declaration order.

The same composition applies to a direct `#[scenario]` selection and to
`scenarios!` discovery. Rule ownership is retained; steps are not hoisted into
a flattened list and deduplicated later. Rule backgrounds must not leak into
feature-level scenarios or cases in another rule; every case in the owning rule
runs that rule's background again.

Observable outcome: the journal fixture below distinguishes every wrong
composition (missing, duplicated, reordered, or leaked background steps) with a
single exact journal assertion, each outline row starts with a fresh fixture,
background failures and skips stop the remaining steps and name the original
background step's source line, and the language server indexes each background
and nested case once at its own source location.

## Dependency and stacking decision

Issue #932 is the prerequisite: it introduces the borrowed flattened case view,
rule discovery in both macros, rule-qualified generated names, and the language
server traversal over `Feature::rules`. It merged to `main` as `eec8a919c`, and
pull request [#1021](https://github.com/leynos/rstest-bdd/pull/1021) closed.

D1 records the rationale. The branch was stacked on the #932 head while that
work was in progress. On 2026-12-12 it was rebased onto `main` at `28206df2`,
which includes #932 and the merged #1043 test-caching change, and pull request
[#1029](https://github.com/leynos/rstest-bdd/pull/1029) was retargeted to
`main`.

## Constraints

- Do not replace the `gherkin` parser or adopt the downstream fork's parser.
  Keep `Feature::rules` ownership and compose backgrounds from borrowed
  `gherkin::Step` values at extraction.
- Do not hoist rule steps into `Feature::scenarios` or deduplicate composed
  steps.
- Do not change feature-level numeric selections. Feature-level cases keep
  their indexes; rule-owned cases follow them in rule and source order.
- Do not add a second Examples row metadata representation. Effective row tags
  continue to flow through `extract_examples` and `ExampleTable::row_tags`;
  runtime metadata and skip policy for Examples tags remain issue #1013.
- Preserve the `*` wildcard behaviour from #932. The background fixture must
  not use `*` steps, so wildcard coverage stays independent.
- Follow roadmap item 13.1.2 and ADR 0018: do not add Gherkin fields to
  `ExecutionError`, and do not require the broader macro-to-runner migration.
  Source metadata is kept beside the generated step invocation.
- Runtime files stay under 400 lines, start with `//!` documentation, and every
  assertion carries a diagnostic message. Markdown follows the repository style
  (en-GB-oxendict, 80-column prose, 120-column code blocks).
- Do not implement issue #934 (its full panic-context format) or issue #1013
  (row metadata and skip policy). This issue coordinates with them by carrying
  the terminal step's own source line through the existing paths.
- Do not modify completed ExecPlan documents.

## Tolerances (exception triggers)

- Files: stop and escalate if more than 30 non-ExecPlan files change.
- Code: stop and escalate if net code changes exceed 1,000 lines, excluding
  this ExecPlan and fixtures.
- Interface: stop and escalate before changing any public runtime API beyond
  additive, macro-internal plumbing.
- Dependencies: stop and escalate before adding or changing any dependency.
- Architecture: stop and escalate if composition cannot remain a borrowed view
  over the parsed AST.
- Iterations: stop and escalate after three failed attempts at the same gate
  for the same root cause.
- Ambiguity: stop and escalate if the issue's journal semantics and the #932
  ordering contract cannot be satisfied together.

## Risks

- Risk: the stacked base moves while this work is in progress. Severity:
  medium. Likelihood: high. Mitigation: keep this branch's commits focused and
  rebase onto the #932 head or `main` once it settles; re-run the affected
  gates after each rebase.
- Risk: adding a source line to generated step data changes snapshots and
  shape-level tests. Severity: low. Likelihood: high. Mitigation: update
  snapshots only after confirming the change is the intended additive line.
- Risk: a journal assertion passes because the fixture is shared between
  cases. Severity: high. Likelihood: low. Mitigation: the outline rows assert
  exact journal contents, so a shared fixture fails on the second row.
- Risk: a sibling rule's background leaks into another rule. Severity: high.
  Likelihood: low. Mitigation: two rules with distinguishable backgrounds and
  exact journal assertions.
- Risk: rule and feature cases with identical display names conflate
  selection or indexing. Severity: medium. Likelihood: medium. Mitigation:
  duplicate-name fixtures at both the macro and language-server layers.
- Risk: failure-location plumbing accidentally changes `ExecutionError`'s
  public shape or locale strings. Severity: medium. Likelihood: low.
  Mitigation: append the generated location beside the error's existing
  `Display` output; no new error fields.

## Progress

- [x] (2026-12-08) Reconnaissance: inspected `main` at `d170154d` and the
      #932 branch at `0380383d`; confirmed #932 composes feature and rule
      backgrounds in `ScenarioEntry::background_steps` and indexes rule
      backgrounds in `process_rule`.
- [x] (2026-12-08) Verified upstream semantics with the Cucumber Gherkin
      reference: Rule-level backgrounds are supported; one background per
      Feature or Rule; each scenario runs both.
- [x] (2026-12-08) Stacked this branch on the #932 head and recorded the
      decision (D1). Rebasing onto the current #932 head followed its draft pull
      request #1021.
- [x] (2026-12-12) Rebased the 22 follow-up commits onto `main` at `28206df2`
      after #932 merged as `eec8a919c` and #1043 merged as `28206df23`.
      Conflicts were resolved in favour of main's `StepCall`/`ComponentConfig`
      refactor while retaining the parallel `step_lines` plumbing, and the
      merged main-side ambiguity guidance was kept beside the new background
      composition guidance in the v0.7.0 migration guide. Assembly snapshots
      are regenerated against the merged generator.
- [x] (2026-12-12) Repaired the post-rebase compile seams that the newer main
      files exposed: `StepDataSlices::step_lines` now carries the runtime
      module's visibility, the `ScenarioConfig` constructors added by #941 and
      #820 set `step_lines`, and the `skip_unless` snapshot config does too.
      The precondition rejection branch declares an empty
      `__RSTEST_BDD_STEP_LINES`, because that branch runs before the populated
      table beside the step loop and its skip handler must still compile.
- [x] Milestone 1: journal fixture and behavioural coverage for composition,
      isolation, outline freshness, edge cases, selection and tags.
  - [x] Added `tests/features/rule_background/{journal,edge,tagged}` fixtures
        and `tests/rule_background.rs`.
  - [x] Focused suite passes: 28 behavioural tests; the runtime reporting
        suite passes 222 tests.
- [x] Milestone 2: terminal step source line carried beside generated step
      invocations for sync and async paths; background failure/skip tests.
  - [x] `ScenarioData`/`ScenarioConfig` carry `step_lines`; the regular and
        outline loops emit `__RSTEST_BDD_STEP_LINES` and append
        `at path:line` to failure and `fail_on_skipped` panics.
  - [x] Added failure and skip fixtures with trailing steps whose distinctive
        panics prove termination.
  - [x] Macro suite passes: 647 tests, including the accepted snapshots.
- [x] Milestone 3: language-server indexing regressions for backgrounds,
      duplicate names, mixed and rule-only features.
  - [x] Added `background_tests.rs` covering mixed, rule-only, empty
        backgrounds, duplicate display names, and Examples column spans.
  - [x] Server suite passes: 239 tests.
- [x] Milestone 4: documentation, migration note, full gates, review, PR.
  - [x] Updated the users' guide, design document, migration guide, and
        CHANGELOG.
  - [x] `make check-fmt`, `make markdownlint`, `make -B spelling`, and the
        `scripts/check_*.py` gates pass.
  - [x] `cargo check -p rstest-bdd-macros --all-features` and targeted
        `cargo clippy -p rstest-bdd-macros --all-targets --all-features`
        pass; the cold dependency build took about 50 minutes under compile
        admission.
  - [x] Draft pull request #1029 published, stacked on #932's #1021.
  - [x] CodeScene findings (large method, argument count) corrected; the
        hosted CodeScene check passes. CodeRabbit documentation findings
        corrected.
  - [x] Post-rebase gates on `main` at `28206df2`: `make check-fmt` and
        `make lint` pass. The focused suites pass: assembly snapshots 3/3,
        `rule_background` 28/28, and language-server background indexing 5/5.
  - [x] `make test`'s preparation families pass on the rebased head; the
        full run is re-run after the first attempt's `cargo-bdd::cli`
        preparation hit its 25-minute per-command bound under a hundreds-deep
        compile-admission queue.
  - [x] Rebased branch pushed as `057aa146`; hosted CI green; pull request
        #1029 squash-merged to `main` as `411f1e6ea`, closing #1016.

## Surprises & discoveries

- The #932 branch already composes the Feature background then the owning Rule
  background in one borrowed iterator (`ScenarioEntry::background_steps`), so
  the follow-up does not need a second composition path. The missing piece is
  adversarial behavioural coverage and the isolation/edge cases, not the basic
  ordering.
- `ParsedStep` currently has no source position; the generated step loop passes
  only the feature path and scenario name to runtime errors. The follow-up must
  carry each step's own line beside the generated invocation so a background
  step's failure names its line without changing `ExecutionError`.
- `gherkin` synthetic test fixtures use a zero position, so the carried line
  must be optional rather than assumed one-based.
- The Cucumber reference confirms one background per Feature or Rule, which
  makes the empty-background and absent-background cases the only structural
  variants to cover.
- `gherkin` 0.16's `excluded_background` description set omits `Rule` and
  `Background`. An *empty* feature background immediately followed by `Rule:`
  therefore swallows the rule header and the rule's background header as
  background description text, turning the rule's scenario into a feature case.
  The empty-background fixture keeps a feature-level scenario between the empty
  feature background and the rule, which is a parser-compatible way to
  represent the same structure. The language-server regression uses the same
  shape so both paths index the rule exactly once.
- #932 later refactored `scenarios!` signature assembly into
  `test_generation/signature.rs`, moved the server's rule-indexing tests into
  `tests/rule_indexing.rs`, and reshaped `scenario_view`. Rebasing kept the
  refactored structure and re-added only `step_lines`; the generated-body
  snapshots were unaffected because the refactor does not touch the
  `codegen/scenario` assembly path.

## Decision log

- D1: Stack this branch on the #932 head instead of duplicating its rule
  discovery. Rationale: the issue explicitly follows #932 and the coding plan
  says to use its case identity; duplicating the parser/macro work would
  produce two competing implementations and merge conflicts. Rebase onto `main`
  once #932 lands.
- D2: Carry step source lines in a parallel `step_lines` collection on
  `ScenarioData`/`ScenarioConfig` rather than adding a field to every
  `ParsedStep` literal. Rationale: fewer construction sites, no equality churn,
  and the metadata stays literally beside the generated invocation. A debug
  assertion pins the length invariant.
- D3: Render a background step's line as an additive `at path:line` suffix on
  the generated panic, and on the `fail_on_skipped` panic. Rationale: satisfies
  the observable requirement without changing `ExecutionError` (ADR 0018 /
  13.1.2) and leaves #934 free to add keyword/example context.
- D4: Add language-server tests only unless they expose a defect. The #932
  traversal already indexes backgrounds once and threads combined background
  indices into outline records; regressions pin it.
- D5: Do not add a new Examples row metadata type. Rule tags reach
  `ExampleTable::row_tags` through `base_tags`; runtime row metadata remains
  #1013's concern.
- D6: Rebase onto the current #932 head once it opened draft pull request
  #1021, so this branch's base is the reviewed #932 head rather than an older
  local commit.

## Outcomes & retrospective

Delivered and merged: issue #1016 closed, and pull request #1029 squash-merged
to `main` as `411f1e6ea` on 2026-12-13 after #932 (`eec8a919c`) and #1043
(`28206df23`) landed. The final rebased head `057aa146` passed every hosted
check, including the three required `build-test` lanes, and the pull request was
`CLEAN`/`MERGEABLE` at merge.

Local focused suites pass: assembly snapshots 3/3, `rule_background` 28/28, and
language-server background indexing 5/5, alongside the wider 647 macro, 239
server, and 222 runtime reporting counts recorded at the earlier head.
`make check-fmt` and `make lint` pass on the rebased tree. `make test` is
dominated by nested-fixture preparation on this shared host; the preparation
tests pass individually (`cargo-bdd::cli` in 105 s), and the full run was
repeated only after a preparation command hit its 25-minute per-command bound
under a hundreds-deep compile-admission queue, which is the contention case the
`.config/nextest.toml` comments already describe rather than a defect in the
change.

The rebase onto the moved `main` needed four mechanical seams, all recorded in
the progress log: the `StepDataSlices` field visibility, the `step_lines`
initialisers in the #941/#820 test constructors, the empty
`__RSTEST_BDD_STEP_LINES` for the precondition branch, and an orphaned doc
block. None changed behaviour.

CodeScene initially flagged the skip generator as a 70-line method and the
executor-loop generators for five arguments. Extracting the forced-failure
panic and passing the grouped `ProcessedSteps`/outline config restored both
generator files to 10.0; `runtime/mod.rs` keeps only its pre-existing
seven-argument finding, which the base already carried. Clippy found a
`single_match_else`/`option_if_let_else` pair in `process_step_lines`, fixed
with `Option::map_or_else`.

CodeRabbit found one real documentation gap: the users' guide did not describe
an empty feature `Background:` immediately before `Rule:` swallowing the rule
header. The later review pass then asked for two precision fixes: a rule
background does run again for later cases in the same rule, and state stored
outside a fixture can outlive an outline row. A final pass showed that
permitted skips did not report the terminal step's line at all. The generated
skip handler now carries it on `SkippedScenario::terminal_line` and in the JSON
report, and a collector test asserts the rule background step's line. The
remaining findings were also corrected: the step's own source line, the
`#[once]` qualification for fixture freshness, the empty-background
requirement, and the excluded sibling-rule fixture.

Merge remains gated on #932's pull request landing on `main`; this branch is
then replayed onto `main`, revalidated, retargeted, and merged.

## Conformance basis

Upstream artefacts:

- Issue #1016, "Follow up Rule support with scoped Rule Background execution",
  with its coding plan.
- Issue #932, including maintainer acceptance notes, and the #932 ExecPlan.
- Cucumber Gherkin reference, `Background` section
  (<https://cucumber.io/docs/gherkin/reference/#background>): Background is
  supported at Rule scope; one background per Feature or Rule.
- Cucumber Pickle compiler `compileRule`
  (<https://github.com/cucumber/gherkin/blob/d79a93edacb4d595df1484fd8ea14c26cf2cd1aa/javascript/src/pickles/compile.ts>):
  feature and rule backgrounds both contribute to a rule-owned pickle.
- Issue #934 (step-failure locations), issue #1013 (Examples tag metadata),
  roadmap item 13.1.2, ADR 0018.

Derived requirements:

- `REQ-COMPOSE`: every selected rule-owned case runs the Feature background
  once, the owning Rule background once, then its own steps.
- `REQ-ISOLATE`: rule backgrounds never run for feature-level cases or cases in
  another rule; every case in the owning rule runs it again, and each outline
  row starts with a fresh case fixture.
- `REQ-SELECT`: feature-level numeric selections are unchanged; rule-owned
  cases are selectable by index and by unambiguous name; tag filters select
  cases without changing background scope or order.
- `REQ-TAGS`: feature, rule, scenario and Examples tags remain attached to the
  cases they describe; a case with a rule tag is selected, and a case without
  it is not.
- `REQ-TERMINAL`: a failure or skip in either background stops the remaining
  steps and reports the original background step's source line. Failures and
  `fail_on_skipped` panics carry it as `at <feature path>:<line>`; a permitted
  skip carries it on `SkippedScenario::terminal_line` and in the JSON report.
- `REQ-LSP`: every background step and nested case, including duplicate
  display names and outline rows, is indexed once at its own source location.
- `REQ-EDGE`: rule-only features, rules without backgrounds, absent Feature
  backgrounds, and empty background blocks behave as composition with zero
  steps. An empty feature background immediately before `Rule:` is a `gherkin`
  parser limitation rather than a zero-step composition: the parser consumes
  the rule headers as description text. The fixture uses a parser-compatible
  layout and the users' guide documents the restriction.
- `REQ-STAR-INDEPENDENT`: the background fixture uses no `*` steps.

## Verification plan

### Abstract model

A parsed feature is a container with optional background steps, an ordered list
of feature scenarios, and an ordered list of rules. Each rule has an optional
background and an ordered list of scenarios. The flattened case order is the
feature scenarios in source order followed by each rule's scenarios in rule and
source order.

For a case `c`, let `F` be the feature background steps (possibly empty),
`R(c)` the owning rule's background steps (empty for a feature-level case), and
`S(c)` the case's own steps. The executed step list is `F ++ R(c) ++ S(c)`. The
case's base tags are `tags(Feature) ++ tags(Rule(c)) ++ tags(Scenario(c))`,
with duplicates removed in first-occurrence order. Row tags add the matching
Examples block's tags to that base.

### Invariants

- `INV-COMPOSE`: executed steps equal `F ++ R(c) ++ S(c)` for every case.
- `INV-ISOLATE`: a feature-level case's list is `F ++ S(c)`; no rule step
  appears in another rule's case.
- `INV-FRESH`: each generated test invocation, including each outline row,
  constructs its own per-test fixture instance. A `#[once]` fixture is shared
  across rows by design and is outside this invariant.
- `INV-TERMINAL`: the position of the first failing or skipping step in
  `F ++ R(c) ++ S(c)` is the position rendered in the panic; no later step
  executes.
- `INV-INDEX`: the multiset of indexed steps and outlines equals the source
  nodes, each once; background records point at the owning containers only.

### Methods per obligation

- `REQ-COMPOSE`, `REQ-ISOLATE`, `REQ-EDGE`: a behavioural journal fixture with
  a feature background, two rules with distinct backgrounds, a feature-level
  control, a rule scenario, a rule outline with two rows, and a sibling rule
  control. Each `Then` asserts the exact comma-separated journal. That single
  assertion rejects a missing, duplicated, reordered, or leaked background.
  Outline rows prove freshness because a shared journal would contain the
  previous row's entry.
- `REQ-SELECT`: parameterized unit tests over the flattened view plus
  `#[scenario(index = …)]`, `#[scenario(name = …)]`, and tag-filtered
  `scenarios!` cases against the journal fixture.
- `REQ-TAGS`: rule tags participate in tag filters and `@allow_skipped`;
  feature-level cases never inherit rule tags. A duplicate-name unit test
  proves name selection reports ambiguity instead of choosing silently.
- `REQ-TERMINAL`: step handlers that fail or skip in the feature background and
  in a rule background, with trailing steps that would panic with a different
  message. `#[should_panic(expected = "<fixture>:<background-line>")]` fails if
  the wrong step terminates the case or if the remaining steps run. A collector
  test calls the permitted-skip case and asserts
  `SkippedScenario::terminal_line()` names the rule background step.
- `REQ-LSP`: unit tests over `index_feature_source` with mixed, rule-only,
  empty-background, and duplicate-name sources; assert step/outline/Examples
  counts, ordering, background index lists, and spans against the source.
- `REQ-STAR-INDEPENDENT`: the journal and edge fixtures contain no `*`; the
  existing `star_steps` suite from #932 remains the wildcard proof.

### Requirement trace

```plaintext
REQ-COMPOSE   -> tests/rule_background.rs journal scenarios
REQ-ISOLATE   -> journal feature control, sibling control, outline rows
REQ-SELECT    -> selects_*_by_index/name in tests/rule_background.rs
REQ-TAGS      -> scenarios!(tags = "@late") and parsing::examples row-tag test
REQ-TERMINAL  -> should_panic(file:line) cases plus the skip collector's
                 terminal_line assertion
REQ-LSP       -> indexing/feature/background_tests.rs
REQ-EDGE      -> tests/features/rule_background/edge/*.feature
REQ-STAR-INDEPENDENT -> every new fixture avoids `*` steps
```

### Gate commands

- `make check-fmt`
- `make lint`
- `make test`
- `make markdownlint` and `make spelling` for documentation
- `make nixie` only if Mermaid changes
- `coderabbit review --agent` after each major milestone, with deterministic
  gates green first

## Milestones

1. Fixtures and behavioural journal coverage; commit.
2. Terminal step source lines and failure/skip coverage; commit.
3. Language-server indexing regressions; commit.
4. Documentation, migration guidance, full gates, CodeRabbit, draft PR; commit.

## Revision / scope note

Scope figures in this plan are measured against the stacked base `0380383d`.
They are re-resolved after any rebase onto a moved #932 head or `main`.
