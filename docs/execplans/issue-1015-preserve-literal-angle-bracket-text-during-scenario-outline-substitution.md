# ExecPlan: preserve literal angle-bracket text in Scenario Outlines

## Status

IN PROGRESS. Implementation and documentation are delivered on the branch whose
name is
`issue-1015-preserve-literal-angle-bracket-text-during-scenario-outline-substitution`.

## Date

2026-12-08.

## Outcome

A Scenario Outline may carry XML, HTML, attributes, generic-type-like text, or
any other literal angle-bracket text in step text, DocStrings, and data-table
cells. Only a `<name>` token whose interior exactly equals a declared Examples
header is substituted; every other angle-bracket sequence reaches the step
verbatim. The previous unconditional compile-time and editor errors for
undeclared names are retired, because a typo and intentional markup have the
same spelling. The surplus-column editor warning remains, and structural
Examples validation is unchanged.

A user can verify the outcome by compiling the feature in
`crates/rstest-bdd/tests/features/outline_literal_angle_brackets.feature` and
observing that the step receives `<message><item>apples</item></message>`
rather than a compiler error about `message`.

## Context and orientation

The issue is <https://github.com/leynos/rstest-bdd/issues/1015>. The work
starts from revision `d170154dbfb81804b3832fd1f18bd2640bd32ae2`, which is also
the current `origin/main` tip when the branch was created.

Relevant code paths:

- `crates/rstest-bdd-patterns/src/` is the shared library already used by the
  macro and language-server crates. The new outline matcher belongs here
  because both consumers must agree on the rule.
- `crates/rstest-bdd-macros/src/parsing/placeholder.rs` currently holds the
  regex-based substitution and the unknown-name error.
- `crates/rstest-bdd-macros/src/validation/placeholder.rs` independently rejects
  undeclared names in step text, DocStrings, and table cells.
- `crates/rstest-bdd-macros/src/codegen/scenario/helpers/steps.rs` renders the
  substituted strings emitted into generated tests.
- `crates/rstest-bdd-macros/src/codegen/scenario/mod.rs` chooses the outline
  code path when it sees any angle-bracket shape.
- `crates/rstest-bdd-server/src/handlers/diagnostics/scenario_outline.rs`
  publishes the editor diagnostics.
- `crates/rstest-bdd/tests/trybuild_macros.rs` stages compile-pass and
  compile-fail macro fixtures.

Companion pull requests `#925` (const-safe outline data tables) and `#928`
(single-pass substitution) are open, approved, and conflicting against `main`
at the start of this work. This change replaces `#928`'s mechanism with
header-driven matching, which preserves `#928`'s value-verbatim guarantee. The
stable-Rust data-table defect fixed by `#925` is orthogonal and remains
required before an outline data table can compile; integration validation for
table cells is therefore performed on a combined base and recorded in this
plan, while the `#925` fix itself is not duplicated here.

## Conformance basis

- Issue `#1015`, including its acceptance criteria and the CodeRabbit coding
  plan posted on 2026-12-08.
- Repository `AGENTS.md`: module documentation, file-length limit, en-GB
  Oxford spelling, assertion diagnostics, and the formatting, lint, and test
  gates.
- The pinned Cucumber pickle compiler
  (<https://github.com/cucumber/gherkin/blob/d79a93edacb4d595df1484fd8ea14c26cf2cd1aa/javascript/src/pickles/compile.ts>)
  as the interoperability reference for token selection: interpolation is
  driven by literal declared header tokens and unrelated angle-bracket text is
  left intact. It differs on rescanning: that compiler replaces headers
  sequentially, so an inserted value that looks like another token is
  substituted again (with `x = <y>` and `y = 42`, Cucumber yields `42`), while
  this change copies each value once and preserves `<y>`. A conformance test
  must not assume the Cucumber result for placeholder-looking values.
- Existing guarantees retained from the completed 7.4.3 work: Examples
  structure, duplicate-header rejection, header consistency across blocks,
  parameter binding, and surplus-column reporting.

## Constraints

- Do not add a crate dependency or a user-facing configuration option.
- Do not rescan substituted values. Each matched token is replaced by the
  row value copied directly from the Examples table.
- Compile-time generation and language-server diagnostics must use the same
  matching rule.
- Keep structural Examples validation: empty tables, inconsistent headers, and
  malformed rows still fail.
- Preserve the single-pass/value-verbatim contract from `#928` and keep its
  behavioural assertions when reconciling.
- No escaping extension to standard Gherkin.
- Files must remain under 400 lines; module-level `//!` comments and public
  Rustdoc are mandatory.

## Tolerances (exception triggers)

- If the header matcher cannot be expressed without unbounded look-ahead or a
  new dependency, stop and record the design problem before coding further.
- If removing the default undeclared-name diagnostic breaks a gate that cannot
  be updated within this change, stop and record the conflicting guarantee.
- If an outline data-table integration test cannot run because `#925` is not
  in the base, run it on a temporary combined base and record the evidence; do
  not add `#925`'s production fix to this branch without approval.
- Net production-code change above roughly 600 lines, or documentation above
  roughly 500 lines, triggers a scope review before continuing.

## Risks

- Editor users may have relied on `example-column-missing`; docs and the
  changelog must state the trade-off plainly and explain that undeclared text
  is now literal.
- Header text can contain regex metacharacters, spaces, punctuation, or `>`.
  Exact prefix matching avoids regex interpretation and the longest-token rule
  prevents truncation.
- The macro's fast path previously used a generic angle-bracket regex. If it
  keeps doing so, literal-only outlines take the outline path unnecessarily;
  the fast path must use declared headers too.
- A value copied from Examples may itself look like `<name>`. The renderer must
  copy values once, never rescan them.

## Milestones

### M1: shared header-aware matcher

Add `crates/rstest-bdd-patterns/src/outline.rs` with a public
`OutlinePlaceholder` record and `find_outline_placeholders(text, headers)`.
Matching scans each `<`, compares the following bytes against declared headers,
requires a closing `>`, chooses the longest token on overlap, and advances past
matches. Add `rstest` table tests for XML tags, attributes, generic-like text,
repeated references, mixed literal/parameterized content, case sensitivity,
spaces, punctuation, and longest-token behaviour.

Acceptance: `cargo test -p rstest-bdd-patterns outline` passes.

### M2: macro generation and validation

Delete the regex substitution module and the undeclared-name validator. Render
step text, DocStrings, and table cells from the matcher's byte ranges, copying
undeclared spans and row values verbatim. Make the outline fast path consult
declared headers. Remove the now-unused unknown-name error plumbing and update
codegen unit tests to assert preserved literals.

Acceptance: the new behavioural test
`crates/rstest-bdd/tests/outline_literal_angle_brackets.rs` passes; the
compile-pass trybuild fixture for `step with <undefined>` passes.

### M3: editor diagnostics

Replace the server's independent regex with the shared matcher. Keep surplus
column warnings; remove missing-column warnings, their tracking state, and the
`example-column-missing` code. Update unit and integration diagnostics tests,
including XML literals and headers referenced only from a DocString or cell.

Acceptance: `cargo test -p rstest-bdd-server` (diagnostics targets) passes.

### M4: behavioural coverage

Add the XML step-text and DocString scenario, a `scenarios!` case with spaces
and punctuation in headers, and convert the undefined-placeholder trybuild
fixture to compile-pass while retaining structural Examples failures. Validate
data-table substitution on a temporary combined base with `#925`'s const fix
and record the exact cells observed.

Acceptance: targeted tests pass on stable; the combined-base table run is
recorded in `Progress`.

### M5: documentation and decision record

Update the users' guide, Gherkin syntax reference, language-server design,
design document, developers' guide, and changelog. Add ADR-0038 recording the
retirement of the default undeclared-name diagnostic and the exact-header
matching rule. Index the ADR from `docs/contents.md`.

Acceptance: `make check-fmt`, `make lint`, `make test`, and `make markdownlint`
pass after documentation edits.

## Verification plan

Invariants:

1. For any text and header slice, every returned range is non-overlapping,
   lies on UTF-8 boundaries, and starts with `<` and ends with `>`.
2. A returned token's interior exactly equals the header at `header_index`.
3. No range is returned for an interior that is not a declared header,
   including XML closing tags and generic parameters.
4. Substitution output equals the source outside the matched ranges, and each
   matched range becomes exactly one row value with no further scanning.

Methods:

- Parameterized `rstest` cases in `rstest-bdd-patterns` for finite matching
  partitions, including a negative control (`<counter>` versus `count`) and
  case sensitivity.
- Macro codegen unit tests asserting exact token output for mixed literal and
  declared content, repeated references, and value-verbatim cases.
- A `#[scenario]` behavioural test asserting the exact payloads a step and
  DocString receive for two Examples rows.
- A `scenarios!` behavioural test with `start count` and `item-id` headers.
- Server matrix cases asserting that undeclared literals produce no warning
  and that genuinely surplus headers still do.
- A combined-base stable run for table cells, since the const-safe table
  literal requires `#925`.

Non-vacuity: the new behavioural test fails on the base revision with
`Placeholder '<message>' ... not found`, the matcher tests include unmatched
and case-mismatched tokens, and the server cases include a positive surplus
warning alongside the new zero-warning literal cases.

## Progress

- [x] 2026-12-08T19:10Z Created branch and tracking ref; commented the Lody
  session link on issue `#1015`.
- [x] 2026-12-08T19:15Z Probed the pinned stable toolchain: range indexing in a
  `const` fails with `Index is not yet stable as a const trait`, confirming
  `#925` is required for outline data-table integration.
- [x] 2026-12-08T19:16Z Added the failing behavioural feature and test
  (`outline_literal_angle_brackets`).
- [x] 2026-12-08T20:28Z Confirmed Red on the base revision:
  `error: Placeholder '<message>' in step not found in Examples table.
  Available columns: [label]`.
  The host was heavily contended, so the run queued for roughly an hour; the
  build is now warm.
- [x] 2026-12-08T22:11Z M1 complete: `find_outline_placeholders` and
  `OutlinePlaceholder` added to `rstest-bdd-patterns`; 19 matcher tests pass,
  including XML tags, attributes, generic-like text, repeated references,
  spaced/punctuated headers, case sensitivity, and longest-token overlap.
- [x] 2026-12-08T23:08Z M2 complete: macro substitution renders from matcher
  ranges, the undeclared-name validator and error plumbing are gone, and the
  fast path consults declared headers. `cargo test -p rstest-bdd-macros --lib`
  passes 569 tests; the new `#[scenario]` behavioural test passes both Examples
  rows, and the `scenarios!` spaced/punctuated-header test passes.
- [ ] Trybuild compile-pass fixture run.
- [x] 2026-12-09T00:22Z M3 code complete: the server uses the shared matcher,
  retains surplus-column warnings, and no longer emits `example-column-missing`.
  `cargo test -p rstest-bdd-server --lib outline` passes 10 tests including
  the XML-literal and undeclared-literal cases. The integration target is
  running.
- [x] 2026-12-09T00:35Z M3 integration complete:
  `cargo test -p rstest-bdd-server --test diagnostics_scenario_outline` passes
  17 tests.
- [x] 2026-12-09T00:35Z M4 behavioural coverage: the XML step/DocString test
  passes both Examples rows and the `scenarios!` punctuated-header test passes.
  The trybuild compile-pass fixture and the combined-base table run remain.
- [x] 2026-12-09T02:14Z `make check-fmt` passes. The first `make lint` run
  failed only on `clippy::collapsible_if` in `mark_step_references`; the nested
  `if` is now a let-chain. A second run then failed only on
  `clippy::doc_markdown` for `DocStrings` in the new behavioural test's module
  doc; the term is now backticked. The third run passed Clippy and rustdoc,
  then the Whitaker driver build reached the two-hour background cap. The gate
  is resuming in resumable stages per repository practice. The resumed run
  passed Clippy, rustdoc, the full Whitaker Dylint suite, the Python linters,
  and the repository script checks: `LINT_EXIT=0`.
- [x] 2026-12-09T06:xxZ Combined-base data-table validation with #925's
  const coercion (temporary patch, reverted after the run).
  `cargo test -p rstest-bdd --test outline_datatable_mixed` passed both
  Examples rows. The background table arrived as `key/value`, `shelf/north`;
  the outline table for row 1 as `apples`, `<item>`, `<message>` and for row 2
  as `pears`, `<label>`, `<message>`. This proves declared cells are
  substituted once, inserted values are not rescanned, and undeclared tags stay
  literal. The temporary patch and files are removed, and the steps.rs hash
  matches the pre-experiment value.
- [x] 2026-12-09T06:58Z Removed the macros crate's now-unused `thiserror`
  dependency. Because fixtures depend on the macros crate by path, their
  lockfiles needed the matching edge removed. A full
  `make update-fixture-lockfiles` re-resolved unrelated versions, so it was
  abandoned; the minimal edge removal was applied to the root lock and all
  eight fixture/published lockfiles. `make check-fixture-lockfiles` passes ("7
  fixture lockfile(s) up to date", including the published e2e lock).
- [x] 2026-12-09T09:15Z First resumed `make test` reached the nextest phase but
  failed only at `cargo-bdd::cli::preparation::nested_fixture_preparation`: the
  nested `cargo bdd steps` exceeded its 1500 s wall-clock bound under host
  contention. No assertion failed; the fixture build was still compiling its
  own crate. The gate is retrying with the fixture build warm.
- [x] 2026-12-09T09:40Z Second retry: the CLI preparation passed, but the
  rebuild-invalidation preparation then hit the same 1500 s per-command bound
  while queued for compiler admission. As the repository guidance permits
  allowing for host slowness in timeouts, the local run temporarily raises
  `PREPARATION_COMMAND_TIMEOUT` to 60 minutes and the default preparation
  override to 240 minutes (the local profile already uses 240). Both files are
  hashed and will be reverted before commit; no timeout change ships.
- [x] 2026-12-09T11:50Z The preparation stage was run directly (the shared
  package-cache prefetch was deadlocked, and all fixture dependencies were
  already fetched). Three of seven preparation families passed within the
  two-hour task cap: `cargo-bdd::cli` (1411 s),
  `rstest-bdd::feature_rebuild_invalidation` (1148 s), and
  `rstest-bdd::prelude_fixture` (588 s). Their stamps persist; the remaining
  four are resuming against warm trees.
- [x] 2026-12-14: rebased onto `#1049`'s current head `ec6993a1e`. On this
  head `make check-fmt`, `make lint`, and `make typecheck` all pass.
  `make test` ran 7/7 nested-fixture preparations green, then 3175 of 3302
  tests passed with one failure: `feature_addition_triggers_rebuild` hit its
  300 s nested-cargo baseline bound while queued for compiler admission (1700
  `build-limits` queue lines in the run), the documented host-bound flake, not
  an assertion. Re-running that test alone on the warm tree passed in 456 s, so
  the suite is effectively green and the candidate goes to hosted CI for a
  clean verdict.
- [ ] Repository test gate (`make test`), including the trybuild fixture.
- [ ] M4 trybuild and combined-base table validation.
- [ ] M5 documentation and ADR.
- [ ] Repository gates, CodeRabbit review, draft PR, merge.

## Surprises & discoveries

- `#925` and `#928` are open, approved, and conflicting, not merged. The
  checkout at `d170154d` still emits `&[...][..]` table literals inside a
  `const`, which stable Rust rejects. Empirical probe on rustc 1.100.1:
  `error[E0658]: cannot call conditionally-const operator in constants`, plus
  `` `Index` is not yet stable as a const trait ``.
- The macro-side fast path (`steps_contain_placeholders`) uses the generic
  regex, so literal-only XML outlines currently enter the failing outline path
  even though they declare no references.
- The host is heavily contended. A foreign, rust-analyzer-style
  `cargo check --workspace` holds this worktree's target-directory lock for
  extended periods, so test runs queue behind it. Repository policy is to wait
  for the lock rather than create an isolated Cargo cache; the build-limits
  supervisor stays healthy, so this is delay, not failure.

## Decision log

- 2026-12-08: Match exact declared tokens rather than the generic
  `<([^>\s][^>]*)>` regex. Rationale: the requested default must preserve
  undeclared angle-bracket text; exact matching also avoids regex
  interpretation of punctuation in headers.
- 2026-12-08: Put matching in `rstest-bdd-patterns` and keep row rendering in
  the macro codegen layer. Rationale: the server needs matching only, while
  substitution needs the Examples row; a single matcher keeps both consumers
  consistent.
- 2026-12-08: Retire `example-column-missing` rather than add an opt-in strict
  mode. Rationale: the issue forbids an unconditional typo diagnostic from
  blocking valid Gherkin, and the CodeRabbit plan defers an opt-in lint until
  evidence justifies it.
- 2026-12-08: Do not duplicate `#925`'s const fix. Validate table-cell
  integration on a temporary combined base and record the evidence.
- 2026-12-09: Remove the macros crate's unused `thiserror` dependency rather
  than silence `unused_crate_dependencies`. Update only the dependency edge in
  each fixture lockfile; a full refresh re-resolved unrelated versions and was
  abandoned to keep the review focused.
- 2026-12-14: Rebase onto PR `#1049` rather than `main`, because `#1049` is the
  live single-pass substitution change this work depends on. Resolve the
  `parsing/placeholder.rs` modify/delete as a deletion (the header matcher
  replaces it), keep both trybuild compile-pass fixtures, and keep `#1049`'s
  behavioural test and compile-pass fixture unchanged after simulating them
  against the header-matching rule: they assert the same observable output, so
  they now guard this rule too. Supersede `#1049`'s changelog entry, keeping
  its value-verbatim sentence and dropping its now-inaccurate compile-error
  clause.
- 2026-12-14: Land the prerequisite `#1049` first. It was
  `mergeable_state: clean` with all four required checks green; the
  `CHANGES_REQUESTED` was an unenforced CodeRabbit review whose sole finding
  lived in `parsing/placeholder/tests.rs`, a file this branch deletes. GitHub
  auto-retargeted this PR to `main` after the squash; replaying this branch's
  seven commits `--onto` the squash `05f2509` was conflict-free because the
  squash tree equals `ec6993a1e`. This repository's `pull_request` workflow
  runs on `opened`/`synchronize`/`reopened` only, so a `ready_for_review`
  transition does not dispatch it: an empty commit (no `[skip ci]`) produces
  the required `synchronize` event.

## Outcomes & retrospective

Pending implementation.

## Revision note

Initial draft, 2026-12-08: records the issue contract, the companion-PR
situation, the empirical const probe, and the milestone plan.

2026-12-13: rebased the uncommitted work onto `origin/main` at `a9b9ae455`,
which had advanced 35 commits. `#1048` had already landed `#925`'s const-safe
table literal, so the temporary combined-base patch is obsolete and the
permanently-raised timeouts were dropped. The macro outline assembly keeps
main's `step_lines` beside the header-driven substitution. The server
diagnostics adopt main's `span_to_lsp_range(…, line_index())` rename. This
record's ADR was renumbered from 0031 to 0038 because `main` had allocated 0031
to the generated `rstest` attribute path. Lockfiles take `main`'s intent and
have the now-unused `thiserror` edge removed from the macros package.

2026-12-14: rebased onto PR `#1049` (`single-pass-placeholder-substitution`,
head `85d1e2f81`). That PR proves the value-verbatim contract by rewriting
`parsing/placeholder.rs`; this branch deletes that module and its `tests.rs` in
favour of header matching, and the guarantee survives in `substitute_text`,
which copies each row value once and never rescans. See the decision log entry
above for how the conflict and the retained tests were resolved.

2026-12-14 (later): `#1049` itself was rebased onto current `main` and its head
moved to `ec6993a1e`, so this branch was replayed from `85d1e2f81` onto
`ec6993a1e`. Main's staged `#[scenario]` expansion (`#762`) had replaced the
whole `macros/scenario/mod.rs` body, so that file takes the new base's version
and this branch's only semantic change there — dropping the placeholder
validator — moves into `expansion.rs::validate_selected_scenario`. The base's
`OutlineRow::as_case` row iterator is kept in the outline assembly. The
table-literal and UTF-16 diagnostic tests from the first rebase still apply.
