# Carry Examples tags into per-row runtime metadata and skip policy (#1013)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances (exception triggers)`, `Risks`, `Progress`,
`Surprises & discoveries`, `Decision log`, `Outcomes & retrospective`,
`Conformance basis`, and `Verification plan` must be kept up to date as work
proceeds.

Status: COMPLETE, except the exact local `make test` gate. This host cannot run
that target to completion; the equivalent evidence and the residual gap are
recorded below. The implementation and its acceptance evidence are otherwise
complete. The plan was authored alongside the implementation from the accepted
issue text and coding plan, so the usual pre-implementation approval gate was
already satisfied by the issue's accepted scope.

## Context and orientation

A Gherkin `Scenario Outline` expands each row of each `Examples:` block into a
separate generated test case. Selection and reporting must agree about that
row: the same effective tag set decides whether the row matches a `tags = ...`
filter, what the report records, what a harness adapter sees, and whether an
`@allow_skipped` tag permits the row to skip when fail-on-skipped is enabled.

Before this work the parser already produced per-row tags, but generated code
collapsed them into the feature/scenario union. The relevant modules are:

- `crates/rstest-bdd-macros/src/parsing/examples.rs` extracts and filters rows.
- `crates/rstest-bdd-macros/src/codegen/scenario/` emits generated tests.
- `crates/rstest-bdd/src/reporting/` records reports.
- `crates/rstest-bdd-harness/` defines harness metadata.

After the change a row's effective tags are the union of the feature, the owning
`Rule:` (when the scenario is rule-owned), the scenario, and the owning
`Examples:` block tags, in that order, without duplicates. Sibling rules and
blocks never contribute tags to one another's rows.

## Behaviour specification

The behavioural fixture is
`crates/rstest-bdd/tests/features/row_tags/row_tags.feature`. Its two-block
outline is the canonical case:

```gherkin
@feature_scope
Feature: Scenarios macro row tags
  @scenario_scope
  Scenario Outline: Check <provider>
    Given the <provider> integration is unavailable

    @optional @allow_skipped
    Examples: Optional providers
      | provider |
      | preview  |

    @required
    Examples: Required providers
      | provider |
      | stable   |
```

The fixture also contains an outline whose steps have no placeholders, a row
that completes successfully, and a row whose trailing step must be bypassed
after a skip. Each generated case must report its own tags and derive its skip
permission from them.

## Constraints

- Preserve the public macro syntax, report schema, and harness schema.
- Use the existing reporting tag type and do not merge tag sets at runtime.
- Keep Rule inheritance upstream. Issue #932 has landed: the parser's
  `ScenarioEntry::base_tags()` yields feature, owning Rule, and scenario tags,
  and each Examples block adds only its own tags on top of that base.
- Leave case naming (#933), source identity (#934), hooks, and the runner
  migration out of this change.
- Keep every code file within the repository's 400-line limit.
- Use `rstest` for parameterized coverage and descriptive assertion messages.
- Do not mutate the parent test process environment; use child processes or the
  existing guarded configuration override.

## Tolerances (exception triggers)

- Scope: the change should stay within the parser, scenario codegen, reporting,
  harness metadata, behavioural tests, and maintained documentation. A required
  change outside those areas is an escalation.
- Size: no ExecPlan file counts towards code-size limits. The implementation
  should remain a focused internal codegen change. A breaking or behavioural
  change to an existing public API is an escalation; an additive test-support
  helper is recorded in the decision log instead.
- Test time: the child-process matrix is bounded to the generated cases for the
  row-tag fixtures; a full child `cargo test` invocation would exceed the
  intended budget.

## Risks

- A tag leak between sibling blocks would make the wrong row skippable. The
  behavioural matrix uses disjoint `@optional` and `@required` tags and asserts
  exact recorded tags.
- The generated case index can drift from the runtime metadata. Case attributes,
  substituted steps, and metadata all use `ExampleTable::cases()`.
- Blank Examples rows can create index gaps. `ExampleTable::cases()` drops them
  once and all three consumers use the resulting dense order.
- `scenarios!` metadata and in-process reports can disagree. The harness asserts
  both are identical for each case.
- Generated `rstest` cases could bind the wrong row. A child-process matrix runs
  the generated cases with fail-on-skipped enabled and disabled.
- A capture cap can truncate output that an existing caller parses, turning a
  successful command into an apparently missing record. The cap is therefore
  opt-in, and the existing helpers keep capturing the whole stream.
- A capped reader sends nothing once the cap is reached, so it cannot learn
  that its receiver was dropped and can drain a surviving descendant forever.
  Dropping the handle sets a shared stop flag, and a regression test keeps a
  writer alive past the cap.

## Progress

- [x] (2026-12-08) Add `ExampleTable::cases()` so case attributes, substituted
  steps, and metadata share one dense row order.
- [x] (2026-12-08) Project one `CaseMetadata` per surviving row into codegen and
  derive `@allow_skipped` from that row's tags.
- [x] (2026-12-08) Emit per-case tag sets and skip decisions, selecting both by
  the hidden `rstest` case index.
- [x] (2026-12-08) Pass the selected tags to reporting, bypassed-step records,
  and harness metadata.
- [x] (2026-12-08) Cover filtered and unfiltered execution through `#[scenario]`
  and `scenarios!`, including placeholder-free outlines.
- [x] (2026-12-08) Add a child-process matrix proving generated cases bind the
  intended row under both fail-on-skipped policies.
- [x] (2026-12-08) Record passed reports and bypassed trailing steps.
- [x] (2026-12-08) Update the users' guide, design document, and changelog.
- [x] (2026-12-08) Clear CodeScene findings by consolidating the new tests.
- [x] (2026-12-08) Keep the split helpers below CodeScene's string-argument
  threshold by grouping the case name, tags, and block class in `CaseContext`.
- [x] (2026-12-09) Pass `make check-fmt`, `make markdownlint`, the focused
  macros and row-tag suites, and all eleven `make lint` steps on the frozen
  working tree (HEAD `8054dca2`, tree fingerprint `465f7bc5`).
- [x] (2026-12-09) Run both macro entry points across unfiltered, filtered,
  and placeholder-free shapes under both policies in a shared bounded child
  matrix (twelve cases each), asserting full case names and counts.
- [x] (2026-12-09) Keep ordinary discovery inert behind a child marker; the
  serialized collector and fail-on-skipped fixtures enable a thread-local
  marker on their own thread.
- [x] (2026-12-09) Bound retained child output during capture: an 8 MiB
  default per stream in the nested-cargo drain, and 32 KiB per stream in the
  row-tag matrix. Superseded on 2026-12-10: the cap is opt-in, the existing
  helpers capture whole streams again, and only the matrix caps at 32 KiB.
- [x] (2026-12-09) Add release-note and migration guidance for
  Examples-level `@allow_skipped`.
- [ ] (2026-12-09) Run `make test` to completion. Two local windows reached
  `prepare-nested-fixtures`, but the nested `cargo bdd steps` child hit the
  harness's own 1500 s wall-clock bound under shared compile-admission
  starvation (349 requests queued), with empty child output and no assertion
  failure. The equivalent evidence is recorded in the verification plan: hosted
  CI run 48334365326 is green (including the all-features suite and doctests),
  and the no-default leg passes 750/750 tests locally with only the three
  host-bound nested-cargo binaries excluded.
- [x] (2026-12-10) Rebase onto the moved `main` (`21657c46`) and resolve the
  two code seams: the outline snapshot now combines the per-row tag arrays with
  `StepContext::insert_step_return`, and the changelog and v0.7.0 migration
  guide keep both the new base entries and the per-row Examples entries.
- [x] (2026-12-10) Re-run the deterministic gates and hosted CI on the rebased
  head. CI published three rounds of findings, all fixed:
  - Run 48441789336 failed the Lint job because the per-stream output cap was
    derived with integer division, which this workspace denies.
  - Run 48447276651 failed every build-test job at the outline snapshot: the
    rebase conflict resolution had taken the intermediate commit's `> >`
    rendering instead of the later commit's `>>`, which is what
    `TokenStream::to_string` produces.
  - Runs 48473492263 missed assertion markers for forced failures, and
    48513775824's Lint job rejected `eprintln!` (`print_stderr`) and a manual
    char comparison in the marker code.
  CI run 48515942856 is green on `9c65c8e0`, the head this plan accompanies.
- [x] (2026-12-13) Rebase onto `a9b9ae455` (main after #1016 scoped Rule
  backgrounds, #1041 docstring media types, #1034 localization loaders, and
  #889 source identity). Main's `ScenarioConfig::step_lines`, `skip_unless`, and
  `components`/`drivers` split all merged cleanly once the per-row policy's
  tag and skip expressions were threaded into the report guard and the
  precondition branch.
- [x] (2026-12-10) Address the formal review's findings: a header-only or
  all-blank Examples table keeps the regular single-test shape, the child
  matrix detects truncated capture, the migration guide qualifies when the
  earlier suite failed, and the CodeScene findings are refactored away.
- [x] (2026-12-10) Distinguish a completed harness assertion from an expected
  forced failure: the harness prints a case-specific assertion-success marker
  after every assertion passes, the matrix requires one marker per expected
  failure, and a negative control rejects a transcript that looks like the
  intended failure but lacks the marker.
- [x] (2026-12-10) Rebase onto `eec8a919`, which brings issue #932's
  rule-owned scenarios, and prove that each Examples row inherits its own
  rule's tags without a sibling leak.
- [x] (2026-12-10) Add the coverage the pre-merge checks require: proptest for
  `ExampleTable::cases()` and the capped drain prefix, a trybuild pass fixture
  for tagged outlines through both macros, and a snapshot of the tagged per-row
  policy expansion.
- [x] (2026-12-10) Address the third assessment round:
  - Added child cases for the `Pass <provider>` and `Bypass <provider>`
    scenarios, so the passing-report and bypassed-step assertions execute in a
    marked child instead of only compiling.
  - Made the per-stream output cap opt-in. The existing bounded helpers keep
    capturing the whole stream, so callers that parse structured output are
    unaffected; only the row-tag matrix asks for the 32 KiB cap.
  - Stopped an abandoned capped drainer with a shared drop flag, and added a
    regression where a surviving writer outlives the collected output.
  - Added the assertion diagnostic the cap test was missing.

## Surprises & discoveries

- `skip!` formats its arguments by reference, so a step handler that passes an
  owned `String` only through `skip!` trips `needless_pass_by_value`. Build the
  message first and drop the owned value.
- `rstest` expands case parameters with their underscore prefix, so a
  `#[case] _provider` parameter trips `used_underscore_binding` even though an
  unused underscore parameter normally does not. The fixture uses `provider`
  and consumes it in the body.
- Module-level documentation must be an inner `//!` comment; an outer `///` on
  the module item is not enough for the repository's lint.
- Splitting the harness assertions into helpers traded one "Large Method"
  finding for module-level duplication and string-argument density. Grouping
  the scenario name, tags, and block class in one `CaseContext`, and giving
  each helper that single argument, cleared both.
- The Linux CI post-test cache/artifact step can hang after the tests pass; a
  bounded job rerun is the recovery path.
- On a shared host, the compile-admission queue can hold a focused test build
  for tens of minutes while other agents' long compiles occupy the slots. A
  build reporting that it waits for a compile slot or a file lock is queued,
  not hung; starting a second build lengthens the queue.
- Generated cases that skip during ordinary discovery can fail a normal suite
  when the ambient fail-on-skipped policy is enabled. A child marker keeps
  those steps inert outside the matrix.
- A size check after capture does not bound memory: the unbounded drain
  channel can grow while the child runs. The cap must apply in the reader.
- A capped reader also has to be stoppable. Once it stops sending, the channel
  can no longer report that the receiver was dropped, so a descendant that
  keeps writing would keep it draining forever. Dropping the handle sets a flag
  the reader checks at its next read.
- The base moved twice during review. The second rebase (`936f9e95` to
  `21657c46`) renamed the generated step-value insertion to
  `insert_step_return`, so the outline snapshot conflicted in exactly the one
  token that both changes touched. Resolving it needs the per-row tag arrays
  from this branch and the renamed call from `main`.
- A snapshot produced by `TokenStream::to_string` has spacing in its contract.
  The first conflict resolution replayed an intermediate commit's rendering
  that still separated the nested generic closes as `> >`; a later commit on
  the branch had already corrected it to `>>`, and that correction was lost
  when the later conflict was resolved as "ours". The repaired line matches the
  generated output byte for byte.

## Decision log

- D1: Use the parser's effective tags as the source of truth. Selection,
  reporting, harness metadata, and skip permission all consume the same slice.
- D2: Treat every Examples-bearing scenario as an outline, including outlines
  with no placeholders in their steps, so the hidden case index is always
  available for per-row metadata.
- D3: Keep one shared step table for placeholder-free outlines. The steps are
  identical per row; only the metadata and policy vary by case index.
- D4: Resolve the tag and permission tokens once before branching between plain
  and harness runtime assembly.
- D5: Assert per-row behaviour with a harness that drains the report collector
  under a process-local lock, backed by a child-process matrix for the actual
  `rstest` case outcomes.
- D6: Do not add a compatibility shim between the per-row metadata and a future
  `ScenarioPlan`. `CaseMetadata` is the handoff value for
  `ScenarioPlanBuilder::tag` and `::allow_skipped`.
- D7: Carry the resolved literals and case policy together as
  `ScenarioTokenInputs`, so plain and harness assembly share one input and
  neither can be called with a mismatched policy. In the behavioural harness,
  carry the name, tags, and block class as `CaseContext` for the same reason.
- D8: Mark matrix children with an environment marker. Ordinary discovery
  leaves the skipping steps inert, while the matrix children apply the policy;
  the serialized collector and fail-on-skipped fixtures enable a thread-local
  marker on their own thread instead of mutating process state for others.
- D9: Cap retained child output in the pipe reader, not after collection, and
  only when the caller opts in. The reader keeps draining after the cap so the
  child never blocks on a full pipe; a post-capture check alone cannot bound
  memory. Because a capped reader sends nothing after the cap, it would not
  notice a dropped receiver, so dropping the handle sets a shared stop flag
  that ends the reader at its next read. Callers that parse structured output
  keep the unbounded helper and are not silently truncated.
- D10: Add one public test-support helper rather than change an existing one.
  `run_bounded_with_timeout_and_output_limit` is additive and opt-in: the
  existing helpers keep their unbounded behaviour, so no caller's semantics
  change. The crate is pre-1.0 and this surface carries no compatibility
  commitment; leaving the matrix on unbounded capture would reintroduce the
  memory exposure this work exists to remove. The decision is recorded here
  rather than raised as an escalation because nothing existing changes shape or
  behaviour. A drainer already blocked in `read` when its writer goes idle
  cannot observe the drop flag until the next byte arrives; that limitation
  predates this change and the regression covers the continuing writer that the
  capped path makes reachable.
- D11: Take the outline path whenever an Examples table has a surviving row,
  even when no step references a declared header, and decide shared versus
  per-row steps inside that assembly. Main's earlier dispatch selected by step
  shape and emitted its named cases without the hidden index, which cannot
  carry per-row tags or skip permission. Selecting by shape would therefore
  silently revert this work for every placeholder-free outline, so the row
  count decides the shape and `steps_reference_headers` decides only the step
  table. A table with no surviving row emits no case attributes, so the
  index-free regular shape stays correct there.
- D12: Pin the full generated case name in the child matrices, not only the
  outcome. Named cases make the expected line differ per row
  (`case_<n>_<block>_<first cell>`), so an assertion on the name also rejects a
  row that bound the wrong Examples block, which an outcome-only assertion
  could miss when both rows skip or both fail.

## Outcomes & retrospective

Every generated Examples case now carries its own effective tags. The same set
selects the case at compile time, is recorded in reports, is presented to
harness adapters, and decides `@allow_skipped`. Feature- and scenario-level
tags keep their previous behaviour. The child-process matrix proves that the
optional row survives fail-on-skipped while the required row fails, that the
same holds for filtered and placeholder-free outlines, and that the passing and
bypassed rows record their own outcomes with their own tags.

The main lesson is to keep the dense case order in one place. Three consumers
previously numbered rows independently; centralizing them in
`ExampleTable::cases()` removed both the tag leak and the blank-row index gap.

The local full-suite gate could not complete on this host. Both `make test`
windows reached `prepare-nested-fixtures`, where the nested `cargo bdd steps`
child hit the harness's own 1500 s wall-clock bound while hundreds of compile
requests waited in the shared admission queue; the child produced no output and
no assertion failed. This is the host's documented admission starvation, not a
defect in this change. Hosted CI run 48566766787 is green on `3d963185`,
including the all-features workspace suite and doctests, on Linux and Windows;
the no-default leg passes 750/750 tests locally with only the three nested
binaries whose preparation exceeds the host's wall-clock bounds excluded.

## Conformance basis

- Issue: <https://github.com/leynos/rstest-bdd/issues/1013>
- Accepted coding plan: [issue comment 7527489648][issue-comment]
- Repository guidance: `AGENTS.md`
- Related decisions: issue #932 (Rule inheritance), issue #933 (case names),
  issue #934 (source identity)
- Design references: `docs/rstest-bdd-design.md` §1.3.4 and the skip-policy
  design section.

## Verification plan

- Invariants:
  1. A surviving row's report tags equal its effective tags.
  2. A row's skip permission is derived from those same tags.
  3. Sibling Examples blocks contribute no tags to one another.
  4. Case attributes, substituted steps, and metadata share one dense index.
- Lemmas:
  1. `ExampleTable::cases()` yields rows in the same order for every consumer.
  2. The hidden case index selects the same row in the step array and metadata.
- Axioms: `gherkin` supplies the block tags; `rstest` supplies one case per
  generated attribute; the reporting collector is process-global.
- Methods and evidence:
  - Parser tables (`crates/rstest-bdd-macros/src/parsing/examples.rs`) cover
    row/tag alignment and blank-row compaction.
  - A property test generates arbitrary Examples layouts — several blocks,
    per-block tags, blank separator rows — and asserts that `cases()` yields
    exactly the surviving rows in order, each with its own block's tags. A
    second property generates arbitrary write chunking and limits for the
    capped drain and asserts the retained bytes are always the written prefix.
  - A trybuild pass fixture compiles tagged outlines through both macros,
    including a placeholder-free outline, and the tagged per-row policy
    expansion has its own insta snapshot.
  - The codegen snapshot and dense-index regression cover case arguments,
    substituted steps, and metadata together.
  - The collector matrix covers exact report tags, status, and forced failure
    for both blocks under both policies.
  - The `scenarios!` matrix runs sixteen child-process cases: the twelve
    filtered, placeholder-free, and policy shapes, plus the passing and
    bypassed-trailing-step scenarios under both policies. The `#[scenario]`
    matrix runs twelve. Each child is bounded at 120 s with an opt-in 32 KiB
    per-stream capture cap, and every case asserts full libtest case names and
    the selected case count.
  - The `scenarios!` harness catches a forced-failure panic, asserts the exact
    tag set, skip reason, skip policy, and provider before resuming the panic,
    and checks the bypass record's row-specific tags. The bypass case the
    matrix selects is what executes the bypass assertion; without it the
    assertion would compile but never run. After every assertion passes, the
    harness prints a case-specific success marker on stderr, so it cannot split
    the `... FAILED` result line libtest writes to stdout; the matrix requires
    one marker per expected forced failure, and a negative control shows that
    an assertion panic (which looks identical to the intended failure) is
    rejected. Ordinary discovery stays inert behind a child marker.
  - `RSTEST_BDD_FAIL_ON_SKIPPED` is set only for matrix children; the
    serialized collector and fail-on-skipped fixtures use a thread-local
    marker instead of changing process-wide behaviour for other tests.
- Non-vacuity: the optional and required blocks carry disjoint tags, the blank
  row precedes a surviving row, the filtered run removes an earlier block, and
  the enabled child run must fail on the required case while the optional case
  passes.
- Residual gaps:
  1. Rule inheritance arrived with issue #932 after this plan was written. The
     rebased branch consumes `ScenarioEntry::base_tags()`, and
     `examples_rows_inherit_only_their_own_rule_tags` proves that sibling
     rules do not leak tags; the gap is closed.
  2. The local `make test` gate is blocked by shared compile-admission
     starvation: `prepare-nested-fixtures` kills its nested `cargo bdd steps`
     child at the harness's own 1500 s wall-clock bound with empty child
     output and no assertion failure (log
     `/tmp/test-issue-1013-gates-resume1.out`; `build-limits-status` reports
     `healthy` with 4/4 slots held and hundreds of requests waiting). This host
     failure is documented in project memory as pre-existing at unchanged
     heads. The equivalent evidence is: hosted CI run 48566766787 is green on
     `3d963185` (Linux all-features suite and workspace doctests,
     Windows default and strict validation, both MSRV); the no-default leg
     passes 750/750 tests locally with only the three nested-cargo binaries
     whose preparation exceeds the host's nested wall-clock bounds excluded
     (`/tmp/test-nodefault-leg-issue-1013.out`); and both row-tag matrices pass
     with and without default features.
  3. The accepted plan's red-stage check against pre-fix code was not run as a
     separate worktree build because it needs the same nested fixture graph the
     host currently starves. The matrix's policy control is the negative
     witness: under the pre-fix scenario-wide policy, the optional row's exact
     tag set would omit `@allow_skipped`, so its forced-failure assertion would
     fail while the required row passes. The behavioural matrix asserts the
     inverse.
  4. A drainer blocked in `read` cannot observe the drop flag until that read
     returns, so an idle surviving writer keeps the thread parked. This is the
     same limitation the uncapped drain has always had; the regression covers
     the continuing writer that the capped path makes reachable.

## Revision note

Initial revision, 2026-12-08: recorded the implemented milestones, the
decisions taken during implementation, the CI and CodeScene findings and their
fixes, and the verification evidence. No remaining work is planned in this
ExecPlan.

Revision 2, 2026-12-09: recorded the rebase onto the moved `main`, the
both-entry-point child matrices, the child-marker isolation, the in-reader
output cap, the migration guidance, and the equivalent evidence for the
no-default leg and hosted CI.

Revision 3, 2026-12-10: recorded the second rebase onto `main` (`21657c46`),
the outline-snapshot and documentation conflict resolutions, and the
re-verification now pending on head `98ee287d` (CI run 48441060610).

Revision 4, 2026-12-10: recorded the third assessment round — marked child
cases for the passing and bypassed scenarios, an opt-in capture cap that leaves
structured-output callers unbounded, the drop flag that stops an abandoned
capped drainer, and the missing assertion diagnostics.

Revision 5, 2026-12-10: recorded the maintainer decision for the additive
public helper (D10), marked the earlier 8 MiB default as superseded, and
documented the blocked-read limitation. Hosted CI run 48473492263 is green on
`a3d66312`.

Revision 6, 2026-12-10: recorded the assertion-success marker contract: the
harness prints the scenario-named marker only after every assertion passes, the
matrix requires one marker per expected failure, and a negative control rejects
an unmarked transcript. Hosted CI run 48488866731 is green on `919e362b`, which
this change follows.

[issue-comment]: https://github.com/leynos/rstest-bdd/issues/1013#issuecomment-7527489648

Revision 7, 2026-12-10: recorded the pre-merge coverage round and the formal
review response: proptests, a tagged-outline trybuild fixture, a tagged policy
snapshot, the developer and users' guide records, the empty-Examples fallback,
the truncation-detecting child checks, and the CodeScene refactors. Hosted CI
run 48566766787 is green on `3d963185`.

Revision 8, 2026-12-10: recorded the rebase onto `eec8a919` (which brought
issue #932's rule-owned scenarios) and the new rule-inheritance coverage. The
per-row tag union now starts from `ScenarioEntry::base_tags()`.

Revision 9, 2026-12-14: recorded the rebase onto `a9b9ae455`. Main's
step-location work added `ScenarioConfig::step_lines` and split component
generation; the per-row policy survives by supplying `tags_expr` and
`allow_expr` to `generate_scenario_guard_instance` and the precondition branch.
`codegen/scenario/mod.rs` outgrew the 400-line limit and its outline helpers
moved to `outline.rs`.

Revision 10, 2026-12-15: recorded the replay onto `f9435d61`, which brings
issue #933's descriptive case names and issue #1015's literal angle-bracket
handling. Replaying 47 commits over a rewrite of the same files would have
resolved the same nine conflicts repeatedly, so the branch landed through one
`git merge --no-ff -X no-renames` of the previous head (`d716be205`) and the
per-row policy was re-integrated once, as the diff against `main`.

Revision 11, 2026-12-15: recorded the dispatch reconciliation between the two
branches. Main selects the outline path by step shape
(`steps_reference_headers`) and emits unindexed named cases there; this branch
selects it by surviving rows because each case needs its own tag set and skip
policy, which requires the hidden case index. The merged dispatch keeps main's
named cases (#933) and takes the outline path for every table with at least one
surviving row, deciding shared versus per-row steps inside the outline assembly
(D11).

Revision 12, 2026-12-15: recorded the child-matrix expectation update. A
generated Examples case now reports as `case_<n>_<label>`; the matrices pin the
descriptive names, so a row bound to the wrong Examples block fails on the
reported name as well as on its skip outcome (D12).

Revision 13, 2026-12-16: recorded the replay onto `origin/main` (`7eebd8dce`).
The branch had carried a prerequisite layer pinning the Mermaid browser
installer; `main` has since dropped that installer for the shared Nixie and
Merman installers and ships its own equivalent pin (`cacbd2663`), so the layer
and its merge commit were dropped rather than replayed. Because 48 commits over
`main`'s rewrite of the same files would re-resolve identical conflicts, the
landing is again one semantic merge of the previous head (`1b9f05772`) onto
`main`, with only the two workflow files conflicting and both resolved to
`main`.
