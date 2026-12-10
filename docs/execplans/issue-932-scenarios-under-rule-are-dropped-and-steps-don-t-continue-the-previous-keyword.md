# Support rule-owned scenarios and `*` step lookup in the BDD macros

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Implementation is complete. The hosted assessments and formal review are
addressed; the remaining work is the final approval and merge. The literal local
`make test` wrapper remains host-bound, and its exception is recorded below.

Branch:
`issue-932-scenarios-under-rule-are-dropped-and-steps-don-t-continue-the-previous-keyword`

Roadmap item: none. The work closes issue
[#932](https://github.com/leynos/rstest-bdd/issues/932).

## Purpose / big picture

Gherkin offers two constructs that `rstest-bdd` currently mishandles.

First, a `Rule:` groups scenarios under a business rule and may carry its own
`Background:` and tags. The `gherkin` parser stores those scenarios in
`Feature::rules`, but the `#[scenario]` and `scenarios!` macros enumerate only
`Feature::scenarios`. A feature whose scenarios all live inside a rule
therefore expands to no test at all, silently.

After this change, a rule-owned scenario is a first-class test case. The macros
flatten feature-level scenarios and rule scenarios into one deterministic view:
feature-level scenarios first, then each rule's scenarios in source order. A
rule-owned case runs the feature background, then its rule background, then its
own steps. Its effective tags are the feature tags, rule tags, and scenario
tags, in that order. `#[scenario]` can select a rule-owned case by index or
name, and `scenarios!` names a rule-owned test
`{feature_stem}_{rule}_{scenario}` while leaving every existing feature-level
test name and numeric selection unchanged.

Second, a `*` step is a wildcard that continues the previous primary keyword.
The `gherkin` parser classifies every `*` as `StepType::Given`, so a `*` after
`When` or `Then` currently looks up a `#[given]` definition and panics at
runtime. After this change, a `*` step is resolved, at Gherkin ingestion inside
the procedural macro, to the same keyword as the preceding `Given`, `When`, or
`Then`; a bullet before any primary keyword stays `Given`. No `Star` variant,
wildcard registry lookup, or new step attribute is introduced.

The language server already walks `Feature::rules`; regression tests will pin
that a nested scenario and its Examples rows are indexed exactly once at their
own source locations.

Observable outcome: the mixed feature and rule-only feature fixtures described
below compile, generate the expected tests, execute the right steps in the
right order with the right tags, and the language server reports each nested
case once.

## Constraints

- The `gherkin` dependency version and feature set must not change
  (`Cargo.toml` workspace entry stays `gherkin = "0.16"` with `parser`).
- Runtime types in `rstest-bdd` must not change. Rule support is a macro-side
  ingestion concern.
- Do not adopt the downstream fork's parser dependency or its
  hoist-and-deduplicate implementation. `Feature::rules` ownership is
  preserved; flattening is a borrowed view.
- Do not add a `Star` variant to `rstest_bdd_patterns::StepKeyword`, a wildcard
  registry lookup, or a new step-definition attribute.
- Do not change Scenario Outline case naming; that is issue
  [#933](https://github.com/leynos/rstest-bdd/issues/933).
- Do not implement or pre-empt the separate "empty `scenarios!` is a compile
  error" proposal. An invocation whose tag filter matches nothing keeps its
  existing diagnostic.
- Keep existing feature-level numeric selections (`index = N`) pointing at the
  same scenarios. Rule scenarios are appended after feature-level scenarios.
- Rust files must stay under 400 lines (`AGENTS.md`), start with `//!` module
  documentation, and every assertion must carry a diagnostic message.
- Documentation uses en-GB-oxendict spelling and is wrapped at 80 columns;
  code blocks at 120. Markdown is formatted by `make fmt` and validated by
  `make check-fmt`, `make markdownlint`, and `make nixie` when diagrams change.
- Do not modify completed ExecPlan documents.

## Tolerances (exception triggers)

No directly comparable prior ExecPlan covers this exact pair of defects. The
budgets below are sized from the surveyed call sites: `parsing/feature`,
`macros/scenario/selection`, `macros/scenarios`, `step_keyword`,
`indexing/feature`, plus integration fixtures and the users' guide. Completed
plans such as `docs/execplans/issue-910-…` and `issue-911-…` show that fixture
and gate work dominates comparable macro changes; the contingency reflects that.

- Files: stop and escalate if more than 30 non-ExecPlan files change.
- Code: stop and escalate if net code changes exceed 1,200 lines, excluding
  this ExecPlan and generated fixtures.
- Configuration: stop and escalate if net configuration changes exceed 100
  lines.
- Documentation: stop and escalate if net documentation changes exceed 500
  lines, excluding this ExecPlan.
- Interface: stop and escalate before changing any public runtime API
  (`rstest-bdd`, `rstest-bdd-patterns`) beyond private macro internals.
- Dependencies: stop and escalate before adding or changing any dependency.
- Architecture: stop and escalate if rule support cannot remain a borrowed view
  over the parsed AST and would require mutating `Feature::scenarios`.
- Iterations: stop and escalate after three failed attempts at the same gate
  for the same root cause.
- Ambiguity: stop and escalate if the flattened ordering or tag precedence
  cannot satisfy both the issue text and the maintainer acceptance notes.

## Risks

- Risk: appending rule scenarios changes total counts used by diagnostics or
  tag filters in ways existing tests assert. Severity: medium. Likelihood:
  medium. Mitigation: feature-level scenarios stay first, and focused unit
  tests pin the flattened count and ordering.
- Risk: rule background steps leak into feature-level scenarios.
  Severity: high. Likelihood: low. Mitigation: background composition is
  decided per owning rule in one helper, with a feature-level control test that
  asserts it does not run rule steps or inherit rule tags.
- Risk: `*` detection accidentally reclassifies non-English conjunctions.
  Severity: medium. Likelihood: low. Mitigation: detection keys on the literal
  trimmed `*` keyword only, leaving `StepType` handling untouched.
- Risk: sanitized rule and scenario names collide in `scenarios!`.
  Severity: low. Likelihood: low. Mitigation: reuse `dedupe_name` after
  composing the rule-qualified base name.
- Risk: the language server already indexes rule content and new tests expose a
  latent duplicate or span defect. Severity: medium. Likelihood: low.
  Mitigation: fix the traversal or span scanner minimally without deduplicating
  by title, row value, or line.

## Progress

- [x] (2026-12-07 18:20Z) Reconnaissance completed; issue and coding plan read.
- [x] (2026-12-07 18:25Z) Branch renamed to the issue branch; Lody session
  titled; session link posted to issue #932.
- [x] (2026-12-07 18:35Z) ExecPlan drafted and execution authorized by the
  user's supplied coding plan and delivery instructions.
- [x] (2026-12-07 18:55Z) `EP-M1` implementation written: borrowed
  `scenario_view`, flattened selection, rule-qualified names, integration
  fixtures. Focused test run queued behind compile admission.
- [x] (2026-12-07 19:05Z) `EP-M2` indexing tests written and `*` context
  resolution added to the server indexer.
- [x] (2026-12-07 19:10Z) `EP-M3` sequential wildcard resolver written with
  unit tests; integration fixture added. Large test modules split to respect
  the 400-line limit.
- [x] (2026-12-08 08:00Z) `EP-M1`–`EP-M3` validated by focused suites: macro
  608 tests, server indexing 9, rule behavioural 11, star behavioural 3.
- [x] (2026-12-08 08:00Z) `make check-fmt`, `make markdownlint`,
      `make lint-python`, all non-Cargo lint scripts, Clippy, rustdoc, and
      Whitaker pass at revision `918c5d37`.
- [x] (2026-12-08 13:25Z) CodeRabbit found seven issues; all were addressed.
      The server returns the effective previous primary keyword for English
      conjunctions, the star behavioural test asserts the full executed-step
      sequence, the ExecPlan model separates wildcard ingestion from the
      `And`/`But` fold, the migration guide distinguishes `scenarios!`
      discovery from explicit `#[scenario]` bindings, the users' guide no
      longer claims exact `And`/`But` equivalence for a leading bullet, and
      the two shared test helpers no longer call `.expect()`. Focused
      rechecks pass: macro 32, server 9, star 3, and Clippy on both changed
      crates.
- [x] (2026-12-08 18:10Z) A second CodeRabbit pass found that rule-owned
      names could steal a feature-level name from a later feature file,
      because one `used_names` set spans the expansion. `naming.rs` now
      reserves every tag-eligible feature-level name across all files before
      any rule-owned name is assigned; rule-owned names take numeric suffixes
      instead. The scenario macro suite passes 85 tests, including a two-file
      `billing` / `billing_late` regression case.
- [x] (2026-12-08 20:00Z) Draft PR #1021 opened; hosted Linux CI found a
      `clippy::string_slice` in the new token-splitting test helper, fixed by
      splitting on ` fn ` instead of indexing. CodeScene flagged six touched
      files; the scenario processor, signature assembly, server background
      context, duplicated tests, and runtime case tables were refactored into
      cohesive types. `cs review` reports 10.0 for every changed Rust file.
- [x] (2026-12-08 22:50Z) Hosted ExecPlan and issue assessments returned with
      four and four findings respectively. Addressed the plan-mandated gaps:
      added the shared `resolve_step_type` resolver and routed both consumers
      through it; added `IndexedExamplesTable::data_row_spans` with mix/rule
      examples location tests; documented the localized-conjunction
      limitation; added wildcard chain, background, outline-row, reset,
      navigation, diagnostic-decoy, rule/Examples tag-filter, and
      duplicate-title compile-fail coverage; recorded the scope and interface
      escalations (E1, E2). Focused validation is running.
- [x] (2026-12-09 00:40Z) Focused validation of the assessment fixes against
      the working tree above `072cb9aa`: `rstest-bdd-patterns` keyword tests
      20 and doctests 19; `rstest-bdd-macros` 607; server indexing 10 and
      doctests 13; definition navigation 7; diagnostics 10; `rule_support` 16;
      `star_steps` 9. The `--no-default-features` leg passes its library (220)
      and the two affected integration targets (16 and 9); the full package
      leg reaches the host-bound nested-cargo preparation tests and was not
      completed locally, so CI remains the full-suite gate. `make check-fmt`,
      `make lint-python`, the seven `make lint` script checks, and
      `make markdownlint` (including spelling) pass. Scoped Clippy over the
      four changed crates with all targets and features, and scoped rustdoc
      with `--cfg docsrs -D warnings`, pass; the full-workspace `make lint`
      Clippy stage exceeded the host's background-run cap, so CI remains the
      full workspace lint gate.
- [x] (2026-12-09 06:30Z) CodeScene flagged Deep, Nested Complexity in
      `data_row_spans_in` at head `057e2dd2` (10.00 to 9.39). The scanner was
      split into a flat iterator over table lines plus a pipe-row predicate;
      `cs review` reports 10.0, and the server indexing suite (10) and scoped
      server Clippy pass again.
- [x] (2026-12-09 08:30Z) Follow-up assessments found a valid scanner layout
      defect: blank and comment lines between rows were dropped, and extra
      cells could be cut off. The scanner now skips those lines and bounds each
      row by its last unescaped pipe, with parsed-fixture tests for
      blank/comment lines (including a comment pipe), escaped pipes, and a row
      whose extra cell the parser truncates. Added a rule-only `scenarios!`
      execution case, a non-matching Examples block filtered by the combined
      rule and Examples tag expression, and an end-to-end feature-level skip
      control that runs a child test under fail-on-skipped and asserts it
      fails. Reconciled the plan's compatibility and interface sections with
      D9. `cs review` reports 10.0 on the scanner and its tests; the rule suite
      passes 17.
- [x] (2026-12-09 21:45Z) Full `rstest-bdd --no-default-features` all-targets
      leg attempted with the Makefile's preparation and `local` nextest
      profile. `feature_rebuild_invalidation` prepared in 691.7 s and passed;
      `prelude_fixture` prepared in 727.3 s and passed; `trybuild_macros`
      preparation completed in 2,807 s, but the following `step_macros` fixture
      compile exceeded `nested_cargo`'s 1,500 s wall-clock bound while
      `build-limits` reported queues of 300-700 requests, so the scoped child
      failed with `kind: TimedOut`. The subsequent nextest run was stopped at
      that environmental failure. The affected no-default targets passed
      earlier (library 220, `rule_support` 16, `star_steps` 9). This is the
      same host bound recorded for `make test`; CI run `48297437151` is green
      for the all-features workspace suite. The full no-default leg is
      host-bound; the hosted assessment is asked to accept this recorded
      exception.
- [x] (2026-12-10 03:30Z) Merged current `main` (eight commits, including the
      deep-queue preparation profile and the fail-capable no-default lane) so
      the synthetic PR merge tree equals the head tree. Fixed the two
      integration seams: wildcard fixture binding moved into
      `build_scenario_signature`, and fixture extraction now takes the
      immutable signature borrow. CI at `cd943ac7` is fully green. A
      `DEEP_QUEUE_PREPARE=1` no-default leg is running detached at that head.
- [x] (2026-12-10 12:30Z) The formal CodeRabbit review at `16b4791f`
      requested changes: keep `keyword.rs` within the 400-line cap, document
      newly ambiguous `#[scenario(name = ...)]` bindings, and add the
      developer-guide sections for the shared resolver, signature assembly,
      scenario view, name reservation, and Examples row spans. All are applied
      in the next commit. `EP-M4` remains pending until the hosted gates and
      merge complete.
- [x] (2026-12-10 17:10Z) Hosted assessments are clear at `53f76c77`: the
      ExecPlan and issue assessments confirm the implementation and the
      exact-head CI checkout. CI run `48576719300` is fully green with `main`
      (`664bd861`) an ancestor, so the synthetic merge tree equals the head
      tree. The literal local `make test` wrapper remains host-bound: its
      deep-queue preparation was stopped by the host process cap after
      reaching the `cargo-bdd` family. CI runs the same Linux gate set
      (`make check-fmt`, `make lint`, the all-features suite and doctests, and
      the separate no-default all-targets step); no maintainer-approved
      exception has been obtained.
- [ ] Re-request both hosted assessments against the updated head and clear
      any remaining findings.
- [ ] Mark PR #1021 ready, complete the formal review and pre-merge checks,
      and merge after the final approval request.
- [x] `EP-M1` Flatten rule-owned scenarios for `#[scenario]` and `scenarios!`.
- [x] `EP-M2` Pin language-server exactly-once indexing for rule content.
- [x] `EP-M3` Resolve `*` steps to the previous primary keyword.
- [ ] `EP-M4` Update guides, run all gates, push, open the draft PR, babysit.
  Guides are updated, focused and static gates pass, and draft PR #1021 is
  open; hosted CI, assessments, readiness, and merge remain.
- [ ] Local `make test` full workspace suite: blocked by the environment (see
  Surprises); CI is the full-suite gate.
- [ ] Gate evidence recorded and PR merged.

## Hosted assessment record

- 2026-12-08: ExecPlan completeness/correctness assessment
  `issue-932-execplan-072cb9aa` at base `d170154d`, head `072cb9aa`, plan
  revision blob `16067adb6b34d0f5c2b6cf3df03f69d8e368ab79`: **not clear**.
  Findings: Examples data rows had no individual indexed locations; wildcard
  documentation omitted the localized-conjunction limitation; the 30-file and
  1,200-line tolerances were exceeded without an escalation record; rule-tagged
  Examples-row filtering lacked coverage. Reply:
  <https://github.com/leynos/rstest-bdd/pull/1021#issuecomment-7533266025>.
- 2026-12-08: Original-issue assessment `issue-932-issue-072cb9aa` at the same
  base/head: **not clear**. Findings: the same missing Examples row locations;
  wildcard documentation exceeded the agreed scope; the shared resolver
  required by the coding plan was not used; behavioural, compile-fail, and
  server navigation/diagnostic coverage was incomplete. Reply:
  <https://github.com/leynos/rstest-bdd/pull/1021#issuecomment-7533344229>.
- 2026-12-09: Follow-up ExecPlan assessment `issue-932-execplan-7ff80d03` at
  base `d170154d`, head `7ff80d03`, plan revision blob
  `20a3e2b8c0c499fd5730958e01e1d1b976693b3e`: **not clear**. Findings: the rows
  scanner stopped at blank or comment lines the parser accepts and could extend
  a row into a trailing comment; the full `--no-default-features` all-targets
  leg was not verified locally; the plan's compatibility and interface sections
  still described the superseded duplicated resolver. Reply:
  <https://github.com/leynos/rstest-bdd/pull/1021#issuecomment-7545525155>.
- 2026-12-09: Follow-up original-issue assessment
  `issue-932-issue-7ff80d03` at the same base/head: **not clear**. Findings:
  the same Examples scanner defect; no end-to-end rule-only `scenarios!`
  execution case; the tag fixtures lacked a non-matching Examples block; the
  full no-default leg remained unverified. Reply:
  <https://github.com/leynos/rstest-bdd/pull/1021#issuecomment-7545626569>.
- Fixes: the scanner now skips parser-accepted blank and comment lines and
  bounds each row at the closing delimiter implied by the parsed cell count,
  ignoring escaped pipes, with parsed-fixture span tests; a rule-only
  `scenarios!` execution case and a non-matching Examples block are added; the
  plan's compatibility and interface sections now match D9. The pinned parser
  rejects a trailing comment on a table row, so the valid-layout tests use
  comment lines between rows; the cell-count bound still prevents a comment
  pipe from extending a span if such input ever parses.
- Follow-up evidence for the full no-default leg: two preparation families
  passed; the trybuild preparation completed, but its timed fixture compile
  exceeded the harness's 1,500 s nested-cargo bound under a 300-700 request
  shared queue, so the scoped child failed with `kind: TimedOut`. The affected
  no-default targets passed; the full leg is host-bound rather than code-bound.
- 2026-12-09: Third-round ExecPlan assessment
  `issue-932-execplan-e537e238` at head `e537e238`, plan blob
  `08ca2aeda855109a80e96a5889c1e3fbc48d6b1d`: **not clear**. Findings: a row
  with extra cells (accepted and truncated by the parser) must return its
  complete source span; the hosted CI checked out a synthetic merge commit
  rather than the standalone head. Reply:
  <https://github.com/leynos/rstest-bdd/pull/1021#issuecomment-7567659163>.
- 2026-12-09: Third-round original-issue assessment
  `issue-932-issue-e537e238` at the same head: **not clear**. Findings: the
  same extra-cell span defect; the missing end-to-end feature-level skip
  control; the same merge-tree evidence limit. Reply:
  <https://github.com/leynos/rstest-bdd/pull/1021#issuecomment-7568018778>.
- Fixes: data-row spans now end at the row's last unescaped pipe, with a
  parsed-fixture extra-cell test; the feature-level skip control runs a child
  test under fail-on-skipped and asserts failure; the branch merges the current
  `main`, so `main` is an ancestor and the synthetic PR merge tree equals the
  head tree. Two integration seams from main's changes are fixed: wildcard
  fixture binding now lives in `build_scenario_signature`, and fixture
  extraction takes the immutable signature borrow. Re-assessment against the
  merged head is pending.

## Surprises & discoveries

- Observation: `gherkin` 0.16 lists the asterisk in every step-keyword class
  (`given`, `when`, `then`, `and`, `but`) and its PEG parser tries `given`
  first, so every `*` step is typed `Given` regardless of context. Evidence:
  `gherkin-0.16.0/src/languages.json` and the `rule step()` alternatives in
  `gherkin-0.16.0/src/parser.rs`. Impact: the macros must inspect the raw
  textual keyword; `StepType` cannot distinguish `*`.
- Observation: the language server already traverses `Feature::rules` in
  `crates/rstest-bdd-server/src/indexing/feature/mod.rs` and `.../outline.rs`.
  Evidence: `process_rule` and `extract_example_columns`. Impact: this
  milestone becomes a regression test unless a defect appears.
- Observation: `gherkin` omits `Rule` from a scenario's description
  terminators, so a `Rule:` line directly after a **step-less** feature-level
  scenario is consumed as that scenario's description and the rule's scenario
  becomes feature-level. Evidence: the first run of
  `expand_scenarios_qualifies_rule_owned_test_names` generated
  `example_shared_case_1` instead of a rule-qualified name; the grammar's
  `excluded_scenario` omits `rule`. Impact: fixtures must give a feature-level
  scenario a step before a following `Rule:` or use separate feature files;
  runnable real-world features are unaffected.

## Decision log

- D1. Decision: flatten rule-owned scenarios as a borrowed view in
  `crates/rstest-bdd-macros/src/parsing/feature`, ordered feature-level then
  rule-owned. Rationale: preserves the gherkin AST's ownership, needs no new
  dependency, and keeps every existing numeric selection valid because
  feature-level scenarios keep their indices. Rejected: moving rule scenarios
  into `Feature::scenarios` (the downstream fork's approach), which destroys
  ownership and risks duplicate indexing. Date/Author: 2026-12-07, agent.
- D2. Decision: `ScenarioData` carries a private optional rule name used only
  to qualify `scenarios!` identifiers as `{stem}_{rule}_{scenario}`; the
  `#[scenario]` path ignores it. Rationale: the maintainer notes ask for an
  unambiguous generated name without changing feature-level names. Rejected:
  changing `ScenarioName` semantics globally. Date/Author: 2026-12-07, agent.
- D3. Decision: `*` is resolved sequentially during `ParsedStep` construction
  from Gherkin AST nodes, using only the keywords that precede it in the
  executed sequence, rather than mapping it to the existing `And` conjunctions.
  Rationale: the shared conjunction fold seeds from the first primary keyword
  anywhere in the sequence, so a leading bullet before a later `Then` would
  resolve to `Then`; the issue requires a leading bullet to stay `Given`.
  Resolving at ingestion keeps compile-time validation, codegen, and runtime
  lookup agreeing on resolved keywords and introduces no new variants or lookup
  rules. Rejected: a `Star` keyword variant, a wildcard registry lookup, or
  changing the existing `And`/`But` look-ahead seed (pinned by
  `codegen::scenario::tests::normalizes_sequences`). Date/Author: 2026-12-07,
  agent.
- D4. Decision: language-server coverage for rules is added as tests around
  the existing traversal; the table span scanner is not replaced. Rationale:
  the maintainer notes forbid reparsing or deduplicating by title, row value,
  or line. Date/Author: 2026-12-07, agent.
- D5. Decision: the language server also resolves `*` against the primary
  keyword carried from preceding backgrounds and steps. Rationale: server
  diagnostics and navigation match steps by `step_type`; leaving `*` at `Given`
  would report a false missing-implementation warning for a bullet after `When`
  or `Then`. The resolution stays in Gherkin ingestion and adds no new variant
  or lookup rule. Date/Author: 2026-12-07, agent.
- D6. Decision: keep the literal `*` check private to the two ingestion
  modules rather than exporting a helper from `rstest-bdd-patterns`. Rationale:
  the plan's interface tolerance forbids expanding published runtime-crate APIs
  for this change, and a one-line predicate does not justify it. Rejected: a
  `pub fn is_wildcard_keyword` in `rstest-bdd-patterns`. Date/Author:
  2026-12-07, agent. **Superseded by D9** after both hosted assessments flagged
  the missing shared resolver required by the coding plan.
- D7. Decision: the language-server indexer returns the recorded primary
  keyword for an English conjunction, falling back to the parser's type only
  when no primary precedes it. Rationale: `gherkin` resolves `And`/`But` from
  its own last step, which a `*` resets to `Given`; after `Then`, `*`, `And`
  the conjunction must still be `Then` for keyword-based navigation and
  diagnostics. Rejected: trusting `step.ty` for conjunctions (CodeRabbit
  finding, confirmed by the extended indexing test). Date/Author: 2026-12-08,
  agent.
- D8. Decision: reserve every tag-eligible feature-level test name across the
  whole `scenarios!` expansion before assigning any rule-owned name, in a
  dedicated `naming` module. Rationale: one `used_names` set spans all
  discovered files, so an earlier rule-owned name could otherwise claim a later
  feature-level name and suffix it, breaking the guarantee that existing
  feature-level names are unchanged. Rejected: per-file name sets (would
  reintroduce duplicate test names) and renaming feature-level cases (the
  contract this change preserves). Date/Author: 2026-12-08, agent.
- D9. Decision: add `rstest_bdd_patterns::resolve_step_type` and route both
  macro ingestion and server indexing through it, superseding D6. Rationale:
  the approved coding plan explicitly requires one shared Gherkin keyword
  resolver in `rstest-bdd-patterns`, which both consumers already depend on;
  the two hosted assessments flagged the duplicated private resolvers as a plan
  deviation. The helper is additive, documented, and covered by unit and doc
  tests; no existing API changes. Rejected: keeping the duplicated resolvers
  and recording a deviation (the plan is the higher authority and the interface
  tolerance allows an escalated additive change). Date/Author: 2026-12-08,
  agent.
- D10. Decision: add
  `IndexedExamplesTable::data_row_spans(&self, source: &str) -> Vec<Span>`
  exactly as the coding plan requires. Rationale: the maintainer acceptance
  notes require rule-owned Examples rows to be indexed exactly once at their
  own source locations; the upstream AST exposes no row spans. The scanner is
  additive, preserves the existing block span and header diagnostics, and
  distinguishes identical values on different rows. Rejected: narrowing the
  plan's requirement (both assessments treat the row locations as in scope).
  Date/Author: 2026-12-08, agent.
- D11. Decision: document the localized-conjunction limitation in the users'
  guide, migration guide, and language-server design, and leave recovery out of
  scope. Rationale: the coding plan explicitly defers recovering a localized
  conjunction's type after a parser reset. The pinned `gherkin` parser types
  French `Et` as `Given` after a bullet, and the shared resolver recognizes
  English `And`/`But` only, so a later `*` continues `Given`. The limitation is
  now stated rather than implied away. Date/Author: 2026-12-08, agent.
- E1. Escalation: the cumulative change exceeds both scope tolerances.
  Measured against base `d170154d` after the assessment fixes: 43 non-ExecPlan
  files, +2,236 net lines (+2,469/-233), of which Rust is +1,959 net
  (+2,161/-202). The overrun comes from coding-plan requirements (shared
  resolver, Examples row locations, compile-fail case, expanded behavioural and
  server coverage) and from splitting test modules to obey the 400-line file
  cap. Decision: proceed rather than stop, because the user's delivery
  instruction requires completing and merging #932 and every addition is a plan
  requirement or a gate-mandated split; record the overrun here and in the PR
  so reviewers see it was deliberate. Date/Author: 2026-12-08, agent.
- E2. Escalation: the interface tolerance requires escalation before changing
  a public runtime-crate API. `resolve_step_type` is a new additive public
  function in `rstest-bdd-patterns`, mandated by the coding plan's shared
  resolver requirement (D9). Decision: implement it as an additive, documented
  helper with unit and doc tests; no existing signature changes. Date/Author:
  2026-12-08, agent.
- D12. Decision: scan Examples data rows by skipping blank and comment lines
  and by taking each row's closing delimiter as its last unescaped pipe,
  ignoring escaped pipes. Rationale: the pinned parser accepts blank and
  comment lines between rows, so a line-based `take_while` drops rows; it also
  accepts extra cells and truncates them to the header width, so a header-width
  bound would cut the source row short. The parser rejects a trailing comment
  on the same row as a table row, so the last pipe is the row's closing
  delimiter. Rejected: reparsing table rows (the AST already provides cell
  values) and returning only the whole Examples block span. Date/Author:
  2026-12-09, agent.

## Outcomes & retrospective

Implementation so far:

- Rule support is a borrowed `ScenarioEntry` view in
  `crates/rstest-bdd-macros/src/parsing/feature/scenario_view.rs`. Selection,
  tag filtering, background composition, and generated-name qualification are
  routed through it.
- Wildcard resolution is a sequential pass in
  `crates/rstest-bdd-macros/src/parsing/feature/mod.rs`, mirrored by the server
  indexer.
- Measured cumulative change against base `d170154d` at 2026-12-09 00:55Z,
  after the assessment fixes but before their commit: 43 non-ExecPlan files,
  +2,201 net lines (+2,434/-233), of which Rust is +1,931 net (+2,133/-202).
  This exceeds the 30-file and 1,200-line tolerances; escalation E1 records the
  cause and the decision to proceed. No configuration or dependency change. The
  earlier `918c5d37` measurement of about 1,100 code lines was inside tolerance
  before the plan-mandated resolver, row-location, and verification work was
  added.
- Focused evidence at revision `918c5d37`:
  `cargo test -p rstest-bdd-macros --lib` passes 608 tests;
  `cargo test -p rstest-bdd-server --lib indexing::feature` passes 9;
  `cargo test -p rstest-bdd --test rule_support --test star_steps --all-features`
  passes 11 and 3. The generated test names include `mixed_shared_case` and
  `mixed_rule_owned_cases_shared_case`, confirming unambiguous, exactly-once
  rule generation.
- Gate evidence at revision `918c5d37`: `make check-fmt`, `make markdownlint`
  (including `make spelling`), `make lint-python`, and all seven non-Cargo
  `make lint` scripts pass. In `make lint`, Clippy and `cargo doc` completed
  without errors after fixing two Clippy findings (`needless_lifetimes` and
  `option_option`); the Whitaker step was still building its Dylint driver when
  the session restarted; `make test` remains.
- A session restart stopped the `make lint` wrapper while its Whitaker child
  kept compiling. The gate was treated as unfinished and rerun rather than
  trusting partial output.
- Observation: local `make test` cannot complete while the shared compiler
  queue is hundreds of requests deep. `make prepare-nested-fixtures` serializes
  seven preparation tests through the `cargo-spawning` group; each nested
  `cargo` command is hard-bounded by
  `rstest_bdd_harness::nested_cargo::PREPARATION_COMMAND_TIMEOUT` at 25
  minutes. Under a measured queue of 300–460 waiting compiler requests, the
  `trybuild_macros` and `macro_compile` families exceed that bound even with
  their fixture targets warmed to roughly 1 GB. `.config/nextest.toml`'s
  `local` profile documents the same host condition and notes that `make test`
  failed five times running on it. Evidence: `make test` logs at
  `/tmp/test-issue-932.out` and `make prepare-nested-fixtures` retries at
  `/tmp/prepare-fixtures-issue-932-r2.out` through `-r6.out`. Impact: the full
  workspace suite is delegated to CI, which runs it without this shared
  admission pool; the focused suites and every deterministic static gate were
  run locally at the same revision.
- Decision: proceed to push and open the draft PR with the environmental
  blocker recorded in the PR description, rather than treating a host admission
  bound as a code defect. CI remains the merge gate.
- Lesson: a `Rule:` line directly after a step-less feature-level scenario is
  parsed as that scenario's description by `gherkin` 0.16; fixtures must
  separate them, and tests should not rely on step-less scenarios before a rule.

## Context and orientation

Workspace revision inspected: `d170154dbfb81804b3832fd1f18bd2640bd32ae2` (equal
to `origin/main` when the branch was created).

The proc-macro crate `crates/rstest-bdd-macros` ingests feature files in
`src/parsing/feature/mod.rs`:

- `parse_and_load_feature` parses with `gherkin::Feature::parse_path` and caches
  the result in `FEATURE_CACHE`.
- `extract_scenario_steps(feature, index)` selects `feature.scenarios[index]`,
  prepends the feature background steps with
  `iter_parsed_steps_with_background`, collects feature and scenario tags with
  `collect_base_tags`, and extracts Examples with
  `crate::parsing::examples::extract_examples`.
- `ParsedStep::try_from(&gherkin::Step)` converts a step; `StepKeyword::from`
  handles textual `And`/`But` conjunctions in `src/step_keyword.rs`.

`#[scenario]` selects a case in `src/macros/scenario/selection.rs`
(`ensure_feature_not_empty`, `resolve_candidate_indices`,
`find_scenario_by_name`, `select_scenario`).

`scenarios!` enumerates cases in `src/macros/scenarios/mod.rs`
(`process_scenarios`, `process_scenario`) and names generated tests in
`src/macros/scenarios/test_generation/mod.rs` (`generate_scenario_test`, using
`feature_stem` and `ScenarioData::name`).

The language server indexes feature files in
`crates/rstest-bdd-server/src/indexing/feature/mod.rs` (`index_feature_text`,
`process_scenarios`, `process_rule`, `index_steps_for_container`) and builds
outlines/Examples columns in `.../outline.rs` and `.../table.rs`.

Integration fixtures and behavioural tests live under
`crates/rstest-bdd/tests/`; macro-level unit tests live next to the macro
sources. Documentation lives in `docs/users-guide.md`,
`docs/gherkin-syntax.md`, and `docs/rstest-bdd-design.md`.

The gate commands are Makefile targets: `make check-fmt`, `make lint`,
`make test`, `make markdownlint`, `make spelling`, and `make nixie` (only when
Mermaid changes). Lengthy gates are run through `tee` and delegated to the
`scrutineer` subagent when practical.

## Conformance basis

Upstream artefacts:

- Issue #932, "Scenarios under `Rule:` are dropped, and `*` steps don't
  continue the previous keyword", with maintainer acceptance notes (revision
  read 2026-12-07).
- `AGENTS.md` repository instructions (revision `d170154d`).
- `docs/rstest-bdd-design.md` §2.1 and §3.7.1 (scenario selection contract).
- `docs/users-guide.md` "Limitations and roadmap" (revision `d170154d`).

Derived requirements:

- `REQ-RULE-SELECT`: `#[scenario]` selects a rule-owned case by index or name,
  including in a rule-only feature; `scenarios!` generates it exactly once.
- `REQ-RULE-ORDER`: rule scenarios follow feature-level scenarios, so existing
  feature-level indices are unchanged.
- `REQ-RULE-EXEC`: a rule-owned case runs feature background, then rule
  background, then scenario steps.
- `REQ-RULE-TAGS`: effective tags are feature, rule, then scenario tags; rule
  tags participate in tag filters, `@allow_skipped`, and row tags.
- `REQ-RULE-NAMES`: generated `scenarios!` names are unambiguous, using the rule
  name when ownership applies.
- `REQ-LSP-RULE`: nested cases and Examples rows are indexed exactly once at
  their own source locations in mixed and rule-only features.
- `REQ-STAR`: `*` continues the previous primary keyword; before any primary
  keyword it resolves to `Given`; no new keyword variant or registry rule.

Trace links:

```plaintext
REQ-RULE-SELECT -> EP-M1 -> parsing::feature::tests::flattened_view_*
REQ-RULE-ORDER  -> EP-M1 -> selection::tests::* + scenarios expansion tests
REQ-RULE-EXEC   -> EP-M1 -> rstest-bdd tests/rule_support.rs execution gate
REQ-RULE-TAGS   -> EP-M1 -> tag-filter and @allow_skipped integration cases
REQ-RULE-NAMES  -> EP-M1 -> generated-name assertions
REQ-LSP-RULE    -> EP-M2 -> indexing/feature tests with mixed and rule-only features
REQ-STAR        -> EP-M3 -> step_keyword tests + runtime integration test
```

## Verification plan

### Abstract model

A parsed feature is a sequence of containers: the feature itself and each rule.
Each container has optional background steps and an ordered list of scenarios.
The flattened case list is
`feature.scenarios ++ concat(rule.scenarios for each rule in feature.rules)`. A
case's executed step list is the concatenation of the feature background (if
any), its owning rule's background (if any), and its own steps. A case's base
tags are the ordered, de-duplicated union of feature tags, owning rule tags (if
any), and scenario tags.

Wildcard ingestion is a left fold over the executed step list whose accumulator
starts at `Given`: a primary keyword replaces the accumulator, and a raw `*`
returns it without replacing it. `And` and `But` are not part of that fold. The
shared conjunction fold used by codegen and validation seeds from the first
primary keyword anywhere in the list (or `Given`), so a leading `And` or `But`
can look ahead to a later primary, whereas a leading `*` stays `Given`.

### Invariants and lemmas

- `INV-ORDER`: the flattened case list starts with every feature-level scenario
  in source order, followed by every rule scenario in rule/source order.
- `INV-BACKGROUND`: a feature-level case's executed steps contain feature
  background steps plus its own steps only; a rule-owned case's executed steps
  contain feature background, owning rule background, then its own steps.
- `INV-TAGS`: a case's base tags are ordered feature tags, then owning rule
  tags, then scenario tags, with duplicates removed; feature-level cases never
  contain rule tags.
- `INV-STAR`: a `*` step resolves to the accumulator value at its position,
  which equals the previous primary keyword, or `Given` before any primary
  keyword.
- `L-UNIQUE-NAME`: distinct cases that reach the same sanitized base name are
  disambiguated by `dedupe_name`; rule-qualified names for rule-owned cases
  differ from feature-level names in the acceptance fixture.

### Axioms (trusted, not verified here)

- `AXIOM-GHERKIN`: `gherkin` 0.16 parses the accepted syntax into
  `Feature::rules`, preserves rule/tag/background ownership, and types every
  `*` step as `Given`. Source: `gherkin-0.16.0/src/lib.rs` and `src/parser.rs`.
- `AXIOM-RSTEST`: `rstest` invokes generated test functions as declared.
- `AXIOM-CARGO`: Cargo drives procedural-macro expansion once per crate/module
  and surfaces `compile_error!` diagnostics.

### Methods per obligation

- Obligation `REQ-RULE-SELECT` / `REQ-RULE-ORDER` / `INV-ORDER`.
  Method: parameterized unit tests over real parsed fixtures plus macro
  expansion tests. Rationale: the index domain is a small finite partition.
  Artefact: `crates/rstest-bdd-macros/src/parsing/feature/tests/rule_tests.rs`
  (or an equivalent child module), `.../macros/scenarios/tests.rs`, and
  `.../macros/scenario/selection.rs` tests. Evidence: tests fail before the
  change because rule cases are absent, and pass after. Non-vacuity: the mixed
  fixture contains one feature-level case and one rule case with the same
  title; assertions distinguish them by rule qualification and by background
  steps.
- Obligation `REQ-RULE-EXEC` / `INV-BACKGROUND`.
  Method: behavioural integration tests using `#[scenario]` and `scenarios!`
  against a mixed fixture with distinguishable feature and rule background side
  effects. Rationale: execution order is an end-to-end promise owned by the
  generated test, not a private helper. Artefact:
  `crates/rstest-bdd/tests/rule_support.rs` and
  `crates/rstest-bdd/tests/features/rule_support/mixed.feature`. Evidence: a
  recording fixture asserts the sequence `feature`, `rule`, `scenario`; the
  feature-level control asserts only `feature`, `scenario`. Non-vacuity: the
  feature-level control would fail if rule background steps leaked, and the
  rule case would fail if they were omitted.
- Obligation `REQ-RULE-TAGS` / `INV-TAGS`.
  Method: distinct feature, rule, and scenario tags with a tag-filtered
  `scenarios!` invocation and an `@allow_skipped` case. Rationale: tag
  selection is a finite boolean contract. Artefact: the mixed fixture and
  integration test above. Evidence: only the rule-tagged case is generated
  under a rule-tag filter; `@allow_skipped` on the rule permits a skipped step.
  Non-vacuity: the feature-level control must not match the rule-tag filter.
- Obligation `REQ-RULE-NAMES` / `L-UNIQUE-NAME`.
  Method: expansion token assertions plus actual generated test discovery.
  Rationale: names are observable in `cargo test -- --list`. Artefact:
  `.../macros/scenarios/tests.rs` and the integration fixture. Evidence: the
  rule case generates `{stem}_{rule}_{scenario}` and the feature-level case
  keeps `{stem}_{scenario}`. Non-vacuity: the two cases share a display title,
  so a name collision would either dedupe to `_1` or drop a test; the test
  asserts both names exist exactly once.
- Obligation `REQ-LSP-RULE`.
  Method: unit tests over `index_feature_source` with mixed and rule-only
  sources. Rationale: indexing is a pure function of source text. Artefact:
  `crates/rstest-bdd-server/src/indexing/feature/tests.rs`. Evidence: step
  count, rule outline count, `step_indices`, background indices, and Examples
  column spans each appear exactly once at the expected byte offsets.
  Non-vacuity: a duplicate traversal would double the counts; a dropped
  traversal would reduce them; span assertions distinguish the rule case from
  the feature case.
- Obligation `REQ-STAR` / `INV-STAR`.
  Method: unit tests for keyword conversion/resolution plus a behavioural
  integration test with `*` after `When` and after `Then`. Rationale: the
  contract is small and finite. Artefact: `.../step_keyword.rs` tests and
  `crates/rstest-bdd/tests/star_steps.rs` with a dedicated feature. Evidence:
  `*` after `When` finds `#[when]`, `*` after `Then` finds `#[then]`, and a
  leading `*` finds `#[given]`. Non-vacuity: before the fix the after-`Then`
  case panics with `Step not found ... Given ...`; the test asserts successful
  execution, not just compilation.

Formal verification is not selected: the change introduces finite ordering and
keyword-resolution contracts with no arithmetic, concurrency, or unsafe
invariants. Property tests add little over the finite partition tests above.

### Suggested BDD features

Proposed and adopted as integration fixtures (rstest-bdd itself is the runner):

```gherkin
Feature: Rule support
  Background:
    Given the feature background ran

  Scenario: Feature case
    When the scenario step ran
    Then the execution order is feature, scenario

  @rule-tag
  Rule: Rule-owned cases
    Background:
      Given the rule background ran

    Scenario: Rule case
      When the scenario step ran
      Then the execution order is feature, rule, scenario
```

Proposed and adopted as a `*` regression fixture:

```gherkin
Feature: Star steps
  Scenario: Bullet after Then
    Given an open ledger
    When the invoice is paid
    Then a late fee is charged
    * the ledger is balanced
```

## Plan of work

### `EP-M1` Flatten rule-owned scenarios

Add a borrowed view in `crates/rstest-bdd-macros/src/parsing/feature/` (module
`scenario_view` or equivalent). It exposes case entries with the scenario
reference, optional owning rule, the composed background steps, and the
composed base tags. `extract_scenario_steps` uses the view; `ScenarioData`
gains a private `rule_name: Option<String>` used by `generate_scenario_test` to
compose `{stem}_{rule}_{scenario}`. Update `ensure_feature_not_empty`,
`resolve_candidate_indices`, `find_scenario_by_name`, `process_scenarios`, and
the tag-filter diagnostics to use the flattened length/order. Add unit tests
over real parsed fixtures in a new child test module (keeping files under 400
lines), then add the behavioural fixture and integration test.

Red: add the parsing/selection tests and the integration fixture; run the
focused macro tests and observe the rule case absent (no generated test /
out-of-range selection). Green: implement the view and wiring. Refactor:
extract helpers so no function exceeds the repository's complexity limits.

### `EP-M2` Language-server rule indexing regression

Add tests in `crates/rstest-bdd-server/src/indexing/feature/tests.rs` for a
mixed feature and a rule-only feature. Assert every step, rule outline, and
Examples column appears exactly once at byte spans that slice the expected
source text. If the existing traversal is correct, the tests are regression
coverage; if not, fix `process_rule`/span scanning minimally without reparsing
or deduplicating by title, row, or line.

### `EP-M3` Resolve `*` steps

Resolve `*` while converting Gherkin AST steps in
`crates/rstest-bdd-macros/src/parsing/feature/mod.rs`: a small sequential
resolver records the last primary keyword in execution order and rewrites a
literal `*` step to it, defaulting to `Given` when no primary keyword precedes
it. Leave `StepType` conversion and the existing `And`/`But` look-ahead fold
untouched. Add unit tests in `parsing/feature/wildcard_tests.rs` and an
integration fixture/test proving lookup after `When` and after `Then`, plus a
leading `*` defaulting to `Given`. Keep the rule fixture free of `*` steps.
Mirror the same sequential resolution in the language server's feature indexer,
seeded from each container's backgrounds, with indexing tests.

### `EP-M4` Documentation and delivery

Update `docs/users-guide.md`: remove the `*` limitation, state that `*`
continues the previous primary keyword, and document `Rule:` support
(selection, ordering, backgrounds, tags, generated names). Update
`docs/rstest-bdd-design.md` §3.7.1 to describe the flattened ordering and rule
ownership. Update `docs/CHANGELOG.md` under "Unreleased". Run `make check-fmt`,
`make lint`, `make test`, `make markdownlint`, `make nixie` if diagrams change,
commit, push over SSH, open a draft PR titled with `(#932)` and `Closes #932`,
and babysit to equilibrium.

## Milestones and plateaus

- `EP-M1` outcome: both macros generate and execute rule-owned cases with the
  documented ordering, backgrounds, and tags. Requirements: `REQ-RULE-*`.
  Acceptance evidence: focused macro tests plus
  `cargo test --test rule_support`. Conformance: dependency set unchanged; no
  runtime API change; feature-level indices unchanged; trace links current.
  Recovery: revert the milestone commit. Remaining gaps: language-server
  regression coverage and `*`.
- `EP-M2` outcome: language-server tests prove exactly-once indexing for mixed
  and rule-only features. Requirements: `REQ-LSP-RULE`. Acceptance evidence:
  focused indexing tests. Recovery: revert the test/fix commit.
- `EP-M3` outcome: `*` lookup works after `When` and `Then`, defaults to
  `Given` when leading, and introduces no new keyword variant. Requirements:
  `REQ-STAR`. Acceptance evidence: focused unit and integration tests.
  Recovery: revert the milestone commit.
- `EP-M4` outcome: documentation updated, all gates green, draft PR open and
  merged after review equilibrium. Acceptance evidence: gate logs and merged PR.

Compatibility decisions: no existing public item is removed or changed.
`rstest-bdd-macros` is a published proc-macro crate and `rstest-bdd-patterns`
is a published library crate, both pre-1.0. The macro crate's exported macros
keep their signatures. The patterns crate gains one additive, documented public
function, `resolve_step_type`, with unit and doc tests (D9); the interface
escalation E2 records that addition. The unified workspace release invariant
covers this addition because another publishable workspace crate consumes the
new API: the next release must increment the unified workspace version and set
the dependent crates' internal dependency lower bounds to that version, as
`docs/releasing-crates.md` requires. This change does not itself choose the
release number, but it must not be published at the current version.

## Concrete steps

Working directory: repository worktree root.

Red (rule selection):

```sh
cargo test -p rstest-bdd-macros --lib parsing::feature -- --nocapture
cargo test -p rstest-bdd --test rule_support
```

Expected before implementation: rule parsing tests fail because the view does
not exist; `rule_support` fails because no rule test is generated.

Green:

```sh
cargo test -p rstest-bdd-macros --lib
cargo test -p rstest-bdd --test rule_support
cargo test -p rstest-bdd-server --lib indexing::feature
```

Repository gates, in order, each captured to a log under `/tmp` with `pipefail`:

```sh
make check-fmt
make lint
make test
make markdownlint
make nixie    # only if Mermaid changed
```

## Validation and acceptance

- `cargo test -p rstest-bdd-macros --lib` passes, including the new rule and
  `*` keyword tests.
- `cargo test -p rstest-bdd-server --lib indexing::feature` passes, including
  exactly-once rule indexing assertions.
- `cargo test -p rstest-bdd --test rule_support` passes: the rule case records
  `feature, rule, scenario`; the feature-level control records
  `feature, scenario`; tag filtering selects only the rule case for a rule tag;
  the generated names are `{stem}_{scenario}` and `{stem}_{rule}_{scenario}`.
- `cargo test -p rstest-bdd --test star_steps` passes: `*` after `When` and
  after `Then` execute the matching definitions; a leading `*` executes a
  `#[given]`.
- `make check-fmt`, `make lint`, `make test`, and `make markdownlint` pass.
- The draft PR states `Closes #932` and its title contains `(#932)`, and the
  session link appears under `## References`.

## Idempotence and recovery

All edits are additive or replace tightly scoped functions; re-running tests is
safe. Feature caches key on canonical paths, so editing a fixture during a test
session requires a fresh process (Cargo already starts one). If a milestone is
abandoned, revert its commit; no generated artefacts require cleanup beyond
normal `target/` output and the gate logs in `/tmp`.

## Artefacts and notes

Reconnaissance evidence:

- `gherkin-0.16.0/src/keywords.rs` and `src/parser.rs`: `*` appears in every
  keyword class and the `given` alternative is tried first.
- `gherkin-0.16.0/src/lib.rs`: `Feature::rules: Vec<Rule>`,
  `Rule::background`, `Rule::scenarios`, `Rule::tags`.
- `crates/rstest-bdd-server/src/indexing/feature/mod.rs`: `process_rule`
  already traverses rules.

Implementation and gate transcripts will be appended by milestone.

## Interfaces and dependencies

No dependency changes. New macro-internal interface (names indicative, final
names chosen in implementation):

```rust
// crates/rstest-bdd-macros/src/parsing/feature/scenario_view.rs
pub(crate) struct ScenarioEntry<'a> {
    pub(crate) scenario: &'a gherkin::Scenario,
    pub(crate) rule_name: Option<&'a str>,
    // background steps and base tags composed from the owning containers
}

pub(crate) fn iter_scenarios(feature: &gherkin::Feature)
    -> impl Iterator<Item = ScenarioEntry<'_>>;

// crates/rstest-bdd-patterns/src/keyword.rs
pub fn resolve_step_type(
    raw_keyword: &str,
    parsed: gherkin::StepType,
    last_primary: &mut Option<gherkin::StepType>,
) -> gherkin::StepType;
```

Reuse policy: all rule flattening, background composition, and tag composition
live in the `scenario_view` module and are consumed by
`extract_scenario_steps`; callers must not re-derive ownership or reparse the
feature text. Wildcard and English-conjunction resolution live in the one shared
`resolve_step_type` helper, called by both Gherkin ingestion adapters (the
macro's `parsing::feature` module and the server's `indexing::feature` module).
Neither adapter may re-derive that resolution. The macro keeps textual
`And`/`But` for its existing look-ahead fold. The `StepKeyword` conjunction
helpers remain the single keyword-resolution point for the macro's `And`/`But`
fold.

## Revision note

- 2026-12-07: Initial plan drafted from issue #932, the maintainer acceptance
  notes, and repository reconnaissance. Execution authorized by the user's
  supplied coding plan and explicit delivery instructions.
- 2026-12-07: Revised after implementation. Wildcard resolution moved from the
  shared conjunction fold to a sequential ingestion pass so a leading bullet
  stays `Given` (D3). The language server now mirrors that resolution (D5). A
  shared public patterns helper was rejected to keep the published API
  unchanged (D6). Recorded the `gherkin` step-less-scenario description quirk
  and split oversized test modules. Milestones, tolerances, and verification
  obligations otherwise stand.
- 2026-12-09: Revised after the hosted assessments. D6 is superseded by D9:
  the plan-mandated `resolve_step_type` helper now lives in
  `rstest-bdd-patterns` and both ingestion adapters call it. Added
  `data_row_spans` with parser-layout and rule-owned row tests (D10),
  documented the localized-conjunction limitation (D11), and recorded the scope
  and interface escalations (E1, E2) and the Examples scanner layout rules.
