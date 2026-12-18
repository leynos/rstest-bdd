# ExecPlan: support block-local headers in Scenario Outline Examples

## Status

IN PROGRESS. The implementation is on
`issue-1012-support-block-local-headers-in-scenario-outline-examples`; the
draft PR is <https://github.com/leynos/rstest-bdd/pull/1110>. A follow-up
assessment asked for repairs to zero-case bulk discovery, raw width validation,
duplicate headers, explicit row identity, and behavioural coverage; those
repairs are implemented and the local formatting, lint, typecheck, test,
Markdown, and Mermaid gates pass. Commit, push, follow-up assessment, review,
and merge remain.

## Date

2026-12-18.

## Purpose / big picture

Each `Examples:` block is an independent source of cases. Its header row names
its variable cells, and a Scenario Outline may declare several blocks with
reordered or additional columns. Placeholders substitute by header name within
the block that produced the row, and both `#[scenario]` and `scenarios!` emit
one case per eligible row without flattening sibling blocks.

A user can observe the result through the behavioural fixture
`crates/rstest-bdd/tests/outline_block_headers.rs`: it asserts exact generated
case counts for both macros, runs both stock rows with exact pairs, DocString
contents, and data-table cells, and proves a tag filter can drop an earlier
block and retain a later block with reordered headers.

## Context and orientation

The issue is <https://github.com/leynos/rstest-bdd/issues/1012>. The branch is
based on `main` at `9eceb8d0eab2f3eeec61e883a313c6a0597858f1` and implements
the accepted Coding Plan posted as
<https://github.com/leynos/rstest-bdd/issues/1012#issuecomment-7527106530>.

Relevant code paths:

- `crates/rstest-bdd-macros/src/parsing/examples.rs` and its `model` child
  own block-local lowering (`ExampleTable`, `ExampleBlock`, `BlockRow`), case
  labels, rendered titles, tag filtering, and original block and row ordinals.
- `crates/rstest-bdd-macros/src/parsing/feature/` loads and caches features.
  Parsed features are validated from raw Examples spans before caching; a parse
  failure prefers a substantiated width mismatch over the parser error.
- `crates/rstest-bdd-macros/src/validation/examples/` owns raw width
  validation, escape-aware delimiter counting, and duplicate-header rejection
  for emitting blocks.
- `crates/rstest-bdd-macros/src/validation/parameters.rs` projects emitting
  block columns onto handwritten `#[scenario]` parameters by normalized name
  and signature order.
- `crates/rstest-bdd-macros/src/macros/scenario/` selects handwritten
  scenarios, applies the narrow empty-outline compatibility rule, and builds
  the generated item.
- `crates/rstest-bdd-macros/src/macros/scenarios/` discovers bulk features,
  skips zero-case outlines, reports an unfiltered no-scenarios diagnostic, and
  emits modules.
- `crates/rstest-bdd-patterns/src/outline.rs` holds the standalone placeholder
  matcher. Its equal-length duplicate rule keeps the earliest header; macros
  reject duplicate emitting headers before reaching it.
- `docs/users-guide.md`, `docs/rstest-bdd-design.md`, and
  `docs/CHANGELOG.md` document the behaviour and diagnostics.

## Conformance basis

- Issue `#1012` and its accepted Coding Plan.
- ADR-0038: undeclared angle-bracket text is literal; no missing-placeholder
  diagnostic is added.
- The pinned Cucumber Pickle compiler treats each Examples block as an
  independent source of `variableCells`, and the official
  `incomplete_scenario_outline.feature` fixture establishes that header-only
  and tableless blocks contribute no cases.
- The merged `#1026` compile-pass fixture pins a placeholder-free handwritten
  `#[scenario]` with one header-only block to the regular single-test shape.
  That narrow compatibility case is preserved; other empty handwritten outlines
  are rejected with a named no-cases error, and `scenarios!` skips zero-case
  outlines.
- `AGENTS.md` rules: 400-line file limit, module comments, assertion
  diagnostics, en-GB Oxford spelling, and the full commit gates.

## Constraints

- No new public types, macro arguments, report fields, or dependencies.
- Keep the feature cache and the pinned `gherkin` dependency.
- Reject duplicate headers in every emitting block for both macros while
  leaving the standalone matcher's earliest-header rule intact.
- Validate raw Examples spans before caching successful parses, including
  Examples under `Rule:` and CRLF/missing-newline input, with validation active
  in both `compile-time-validation` feature configurations.
- Keep source identity: each block has its original ordinal and line, and each
  row records its original ordinal within that block.
- Preserve ordinary scenario and no-`Examples:` diagnostics.
- Files stay under 400 lines; tests live beside their owning modules.

## Tolerances (exception triggers)

- Scope: stop if an assessment repair needs a new public API, macro argument,
  report field, dependency, or changes outside the parsing, validation, macro
  expansion, and documentation paths listed above.
- Tests: stop if a required gate fails for an unrelated repository or host
  defect that cannot be corrected within this scope, and report the exact log.
- Size: stop if any changed Rust file exceeds the 400-line limit and cannot be
  split by cohesive responsibility within this scope.
- Time: there is no wall-clock limit, but a blocked compile-admission or
  infrastructure failure is reported rather than bypassed.

## Risks and tolerances

- Raw table rows can include escaped pipes, backslashes and trailing comments;
  delimiter counting must follow Gherkin's escape rules and ignore comments
  after the closing pipe.
- The pinned parser truncates overlong rows, so only raw span validation can
  detect them.
- A tag filter that removes every block must keep its specific no-match
  diagnostic; an unfiltered empty directory must report the directory literal,
  but an existing error or adapter warning suppresses that extra diagnostic.
- `scenarios!` reservations must skip zero-case outlines so a phantom outline
  cannot displace a sibling test name.
- Stop and record if a required gate cannot run because of host admission or
  an unrelated infrastructure failure.

## Milestones

1. **Block-local lowering and binding.** Replace the shared-header model with
   ordered blocks, block-local placeholder substitution, signature-order case
   cells, and named parameter binding. Delivered in commits `261098a26` and
   `5cd6e8855`.
2. **Assessment repairs.** Add raw span validation, duplicate-header rejection,
   row ordinals, zero-case bulk skipping, the unfiltered empty diagnostic,
   exact behavioural coverage, and documentation updates. Delivered locally
   with all repository gates passing.
3. **Verification and merge.** Run the repository gates, commit, push, obtain a
   clear follow-up assessment and review, then merge when checks are green.

## Progress

- [x] (2026-12-18) Block-local model, extraction, substitution, and handwritten
      binding.
- [x] (2026-12-18) Stock and empty-sibling behavioural fixtures through both
      macros.
- [x] (2026-12-18) Raw Examples span validation before caching, with
      escape-aware counting and unconditional tests in both feature
      configurations.
- [x] (2026-12-18) Duplicate-header rejection for emitting blocks in both
      macros; unrequested block-specific duplicates and `scenarios!` are
      covered.
- [x] (2026-12-18) Explicit `BlockRow` ordinal preserving source identity
      through filtering.
- [x] (2026-12-18) Bulk zero-case outline skip and unfiltered no-scenarios
      diagnostic with tag-filter and warning precedence.
- [x] (2026-12-18) Exact pair/case-count coverage, filtered later-block
      reordered headers, all empty-block positions, malformed later-block
      fixtures, and compile-fail fixtures for no-cases, duplicate headers, and
      empty bulk results.
- [x] (2026-12-18 06:55Z) `make check-fmt`, `make markdownlint`, and
      `make nixie` pass.
- [x] (2026-12-18) `make lint` and `make typecheck` pass after Clippy fixes for
      method references, redundant result wrappers, and test indexing.
- [x] (2026-12-18) Full `make test` passes: workspace nextest 3500 passed (22
      skipped), `rstest-bdd` no-default-features 3 passed, the all-features
      suite 1196 passed, fixture lockfiles and doctests pass, and pytest reports
      724 passed. The updated Tokio E002 compile-fail snapshot is verified.
- [ ] Commit and push, follow-up assessment, review, merge.

## Surprises and discoveries

- Observation: the pinned `gherkin` 0.16.0 parser truncates only overlong rows,
  while short rows fail parsing. Evidence: the raw span test asserts the parsed
  width is 2 for a three-cell row before the raw validator rejects it. Impact:
  both parsed-span validation and parse-failure fallback are needed.
- Observation: empty `scenarios!` expansions were previously accepted silently
  when unfiltered, but adapter diagnostics rely on keeping warnings visible.
  Evidence:
  `codegen::policy_diagnostics::tests::resolver_failures::empty_expansion`.
  Impact: the generic empty diagnostic is suppressed by adapter warnings, while
  a tag filter's specific no-match diagnostic is always kept.
- Observation: the previous handwritten empty-outline compatibility rule was
  broader than the `#1026` fixture. Evidence: that fixture contains one
  placeholder-free header-only block. Impact: the compatibility rule now admits
  only a single header-only block; tableless, blank-row, placeholder-bearing,
  and multi-block empty outlines report the named no-cases error.
- Observation: the new unfiltered no-scenarios diagnostic supersedes the
  `#887` pass fixture `policy_e002_empty_expansion`, which pinned that an empty
  `scenarios!` invocation compiled so E002 would not fire. Evidence: the full
  test gate failed only on that fixture with `no scenarios found`. Impact: the
  fixture is now a compile-fail snapshot whose sole error is the no-scenarios
  diagnostic, which still proves E002 does not fire.

## Decision log

- **Duplicate headers:** the matcher keeps first-wins so standalone pattern
  users remain total; macro validation rejects duplicates in emitting blocks
  before substitution, naming the block and its columns.
- **Empty handwritten outlines:** a placeholder-free outline with a single
  header-only block keeps the `#1026` regular single-test shape. Any other
  handwritten outline with no eligible rows reports a named no-cases error;
  `scenarios!` skips zero-case outlines and reports the bulk empty result at
  its boundary, unless a tag diagnostic, another error, or adapter warnings
  already apply.
- **Raw widths:** parsed rows remain checked against their own header, and
  parsed table spans are checked against the rewritten source before caching.
  Failed parses use a text fallback only when it substantiates a width mismatch.
- **Missing placeholders:** undeclared angle-bracket text stays literal per
  ADR-0038; no missing-placeholder diagnostic is added.
- **Empty bulk invocation versus E002:** an unfiltered `scenarios!` expansion
  producing no tests now reports `no scenarios found in ...`, including a
  feature file with no scenarios. E002 remains silent on such an invocation
  (decision `D46`), and the `policy_e002_empty_expansion` compile-fail snapshot
  pins that absence.
- **Validation shared:** both macros call one duplicate-header validator and
  one reference-header predicate; the standalone matcher is unchanged. Date:
  2026-12-18.

## Verification plan

- **V1 — block-local substitution and case mapping.** Invariants: every
  emitted case uses its own block's headers for step text, DocStrings, and
  data-table cells; handwritten parameters bind by normalized name in signature
  order. Method: behavioural fixture
  `crates/rstest-bdd/tests/outline_block_headers.rs` runs exact case names and
  child libtest pairs; `outline_placeholder` and `scenarios_macro` integration
  tests cover substitution. Evidence expected: exact case lists
  `case_1_standard_ordering_apples` and `case_2_supplier_ordering_3`, and each
  child case observes its declared pair.
- **V2 — empty blocks and boundaries.** Invariants: header-only or tableless
  blocks emit no cases without hiding populated siblings in any position;
  `scenarios!` skips zero-case outlines; handwritten outlines reject all empty
  forms outside the single-block `#1026` compatibility case. Method: unit
  tables, property tests, behavioural fixtures, and `trybuild` snapshots.
  Non-vacuity: removing `has_cases` or the bulk skip produces a phantom test or
  a missing-case count failure in the fixtures.
- **V3 — raw width validation.** Axiom: the pinned parser's truncation
  behaviour is established by
  `span_validation_catches_a_row_the_parser_truncated` and the pinned
  dependency version. Invariants: parsed rows match their block header, raw
  spans match header width before caching, escaped pipes are not delimiters,
  and CRLF/final-newline-free input is accepted. Method: unit tests in
  `validation/examples/tests.rs` and feature-loading tests in
  `parsing/feature/examples_validation_tests.rs`, run with and without
  `compile-time-validation`; a real malformed later-block fixture produces the
  compile-fail snapshot. Non-vacuity: the parsed-width assertion proves the
  parser really truncates before the raw validator runs.
- **V4 — duplicate headers.** Invariant: every emitting block rejects duplicate
  headers with the block and columns named; non-emitting blocks are ignored;
  standalone pattern matching remains first-wins. Method: parameter tests, bulk
  expansion tests, and the compile-fail snapshot for
  `scenario_outline_duplicate_headers`. Non-vacuity: the unrequested
  block-specific duplicate case fails if only requested columns are checked.
- **V5 — source identity.** Invariant: block and row ordinals remain the
  original source positions after tag filtering and cloning. Method: property
  test over generated rows and the block/row ordinal tag-filter test.
- **V6 — bulk empty diagnosis.** Invariant: unfiltered no-match reports the
  directory literal unless another error or adapter warning applies; a tag
  filter keeps its own diagnostic even beside adapter warnings. Method:
  expansion unit tests, `rstest_dependency` tests, and the compile-fail
  snapshot for `scenarios_empty_outline`.
- **Axioms and residual gaps:** third-party `gherkin` and `rstest` internals
  are not re-proved; their observable boundaries are exercised by the fixtures.
  No formal proof obligation is introduced by this presentation and
  control-flow change.

## Outcomes and retrospective

The implementation and local acceptance evidence are complete. Block-local
Examples headers, duplicate-header rejection, raw span validation, source
ordinals, zero-case bulk skipping, the unfiltered empty-result diagnostic, and
the narrow `#1026` handwritten compatibility case are covered by unit,
property, behavioural, compile-fail, and snapshot tests. `make check-fmt`,
`make lint`, `make typecheck`, `make test`, `make markdownlint`, and
`make nixie` pass. The only behavioural fixture outside the issue's direct
tests was `policy_e002_empty_expansion`, which now records the new
empty-expansion diagnostic while still proving E002 does not fire. Remaining
work is publication, follow-up assessment, review, and merge on PR `#1110`.

## Revision note

2026-12-18: added the mandatory tolerances, verification plan, discoveries,
decision log, and outcomes sections; recorded the full gate evidence, the
narrow single-block compatibility rule, and the E002 compile-fail fixture
update. Rebased onto `main` at `9eceb8d0e`. Remaining work is commit and push,
follow-up assessment, review, and merge.
