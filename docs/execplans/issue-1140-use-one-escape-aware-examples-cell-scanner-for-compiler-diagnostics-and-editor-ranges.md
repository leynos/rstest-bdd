# Use one escape-aware Examples cell scanner for compiler diagnostics and editor ranges (issue 1140)

This ExecPlan is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises and discoveries`, `Decision log`,
`Outcomes and retrospective`, `Conformance basis`, and `Verification plan`
must be kept up to date as work proceeds.

Status: COMPLETE (draft PR #1161)

Branch:
`issue-1140-use-one-escape-aware-examples-cell-scanner-for-compiler-diagnostics-and-editor-ranges`

## Purpose and big picture

`rstest-bdd` reads Examples tables in three places: the macro diagnostics
fallback after a Gherkin parse failure, the macro width validation on parsed
spans, and the editor's span extraction in the language server. Each place
currently decides cell boundaries with its own pipe counting or escape
scanning. This plan replaces those copies with one escape-aware scanner in
`rstest-bdd-patterns` that both the macro and the server import, so that a row
such as `| a \| b | c |` has the same logical width in a compiler error and in
editor spans.

The scanner lives in `crates/rstest-bdd-patterns/src/examples.rs` as pure
functions over a row string. The macro crate uses it for width recovery and
the accepted-parsed-row check, and the server uses it for header cell and data
row spans. The work is done on a branch rebased onto the block-local Examples
headers work (PR #1110) so the reported block/index coordinates match that
model.

## Constraints

- Product owner for the row scan: `rstest-bdd-patterns::examples`; no second
  production scanner may remain in the macro or server crates.
- Valid input uses the parser-provided table structure. Raw recovery runs only
  after a parse failure and only where an Examples block and malformed row are
  unambiguous.
- No production dependency may be added. The scanner uses `core` only.
- Files stay at or below 400 lines, modules start with `//!`, public items have
  Rustdoc examples, and assertions carry diagnostics. Prose uses
  en-GB-oxendict spelling at 80 columns.
- The compiled crate uses `verus` proof attributes behind
  `cfg(verus_keep_ghost)`; ordinary builds erase them. Do not add `unsafe`.
- The scanner's surface is recorded in `tools/public-api/rstest-bdd-patterns.api`
  by `make update-public-api` after review.

## Tolerances (exception triggers)

- Scope: if more than 20 files or 1000 net lines (code plus docs, excluding
  this ExecPlan) are needed, stop and report.
- Interfaces: if a public API must change beyond the new patterns-crate items,
  stop and report.
- Tests: if a gate still fails after two fix attempts, stop and report the
  logs.
- Ambiguity: if the block-local model conflicts with a Gherkin parse outcome,
  record the case and preserve the original parser error.

## Risks

- Risk: an incorrect escape transition regresses either accepted rows or
  malformed-row recovery. Mitigation: `proptest` against an independent
  renderer and parser oracle, plus explicit named cases for odd and even
  backslash runs.
- Risk: the Verus bridge check refuses a proof that duplicates the kernel.
  Mitigation: keep the scanner pure and import the production file with
  `#[path]`, as `verus/harness_borrow` does.
- Risk: rebasing onto PR #1110 conflicts with `main`. Mitigation: the branch is
  cut from the 1110 head and the 1110 files are the integration base; keep
  1110 changes intact and add 1140 work on top.
- Risk: public-API drift. Mitigation: run `make update-public-api` and review
  the diff in `tools/public-api/rstest-bdd-patterns.api` in the same commit.

## Progress

- [x] (2026-12-31) Rebasing branch onto block-local base and setting Lody
      session title.
- [x] (2026-12-31) Added `rstest-bdd-patterns::examples` scanner (`scan_row`,
      `RowScan`, `Framing`, `cell_count`, `cell_spans`, `Bounds`) with 13
      passing unit and proptest cases including independent renderer and
      gherkin parser comparison.
- [x] (2026-12-31) Wired macro raw fallback and span validation to the shared
      scanner; restored the `compile-time-validation` gate around
      `validate_examples_in_feature_text`; added tests for ambiguity, locale
      directives, comment and DocString lookalikes.
- [x] (2026-12-31) Wired server header and data-row spans to the scanner and
      removed `unescaped_pipe_positions`.
- [x] (2026-12-31) Added `verus/examples/main.rs` proof root (29 verified,
      0 errors in the sandbox Verus), negative control N6, multi-root Makefile
      support, bridge-checker extension, contract tests, and CI path filters.
- [x] (2026-12-31) Verified macro validation tests pass with and without
      `compile-time-validation` (45 and 29 cases), server indexing tests pass
      (75 cases), and the scanner tests pass (17 cases). Recorded the new
      `rstest-bdd-patterns::examples` items in the public API baseline.
- [x] (2026-12-31) Focused tests re-run after the final edits: macro
      validation 45 passed with `compile-time-validation` and 46 passed without
      it (the no-feature run includes the disabled-feature test); patterns
      scanner 17 passed; server indexing 75 passed; workspace build with
      `--workspace --all-targets --all-features` finished cleanly. Markdown
      lint, spelling, nixie, script contract tests, Verus main and N6, and the
      bridge check pass.
- [x] (2026-12-31) Opened draft PR
      <https://github.com/leynos/rstest-bdd/pull/1161> against
      `issue-1012-support-block-local-headers-in-scenario-outline-examples`.
- [ ] (pending) `make test` full run (cargo-bdd CLI tests are environment-
      sensitive on a contended host: preparation stamps race across concurrent
      sessions; the failures observed were `owned packages that contributed no
      recorded artefact` and nested build-lock diagnostics, not this change),
      `make public-api` (times out on the shared rustdoc queue); draft PR #1161
      opened against PR #1110's branch.

### Mutation-testing evidence

Focused `cargo-mutants --no-config -p rstest-bdd-patterns -f
crates/rstest-bdd-patterns/src/examples/scanner.rs -f
crates/rstest-bdd-patterns/src/examples/bounds.rs -- --lib examples` lists 51
mutants. The shared compile queue gives each mutant a 150-200 s build, so a
complete run was not finished in this environment. The partial runs gave:

- `Bounds::len -> 0` and `Bounds::is_empty -> true` survived and were killed by
  adding forward-range assertions to `Bounds` unit tests.
- `trim_padding` `left < right` -> `left <= right` survives trivially: the loop
  body does not run once `left == right`, so the mutant is an equivalent
  comparison.
- `trim_padding` `left += 1` -> `left *= 1` and `right -= 1` -> `right /= 1`
  make the padding scan non-terminating on padding bytes and are caught only
  by the test timeout, not by assertions. They are reported as timeout, not
  killed, and a follow-up could bound the loop with a slice scan.
- No `scanner.rs` mutants had completed before the run was stopped, so no
  survivor claim is made for the scanner yet; the proptest reference model and
  named regression cases are the compensating evidence, and a fresh run on a
  quiet host is the follow-up.

Manual negative controls (outside `cargo-mutants`, per the testing strategy):

- Verus N6 (`verus/examples/negative/main_sticky_spec.rs`) replaces escape
  parity with a sticky variant and fails `lemma_escaped_true_step` at the
  expected region; sandbox Verus reports `11 verified, 1 errors`.
- `deleting_a_real_separator_yields_a_short_row` and
  `adding_a_real_separator_yields_a_truncated_row` in the scanner proptests
  mutate a rendered row and require the scanner and parser to agree on the new
  width.

## Surprises and discoveries

- The branch was created from `main`, but the block-local model from issue
  #1012 (PR #1110) is not merged yet. Rebase onto
  `origin/issue-1012-support-block-local-headers-in-scenario-outline-examples`
  keeps the integration point the issue requires.
- A raw line has separators at `|` not preceded by an odd-length backslash run.
  The LSP's previous `unescaped_pipe_positions` tracks a single `escaped`
  boolean and is correct for odd/even runs but silently discards trailing
  garbage after the last separator. The new scanner exposes framing explicitly.
- A trailing Gherkin comment can contain unescaped pipes. The original scanner
  design took the last separator as the closing delimiter, which misread
  `| a | # comment | with pipe` as two cells. Framing now chooses the last
  separator whose tail is empty or a comment, so comment pipes are excluded.
- `verus/examples/main.rs` needs the production `RowScan` twin inside a `verus!`
  block with the same fields and derives; Verus treats the fields of an opaque
  datatype as inaccessible to the contract's `spec_separators` otherwise.
- The bridge checker's declaration parser did not accept generic type
  parameters (`RowScan<'a>`) or a second `verus!` block chosen by
  `cfg(verus_keep_ghost)`; both were extended. The pinned prover-tools prints
  the failing function's contract line, so N6's expected region is the
  `scan_row` `verus_spec` attribute lines rather than the seeded spec line.

## Decision log

- Decision: treat a row as framed only when it opens with padding and a
  separator and its last separator whose tail is empty or starts a comment
  closes it. Rationale: Gherkin's `comment_no_nl` permits unescaped pipes in a
  trailing comment, so the last separator in the line is not always the
  closing delimiter (`| a | # comment | with pipe` has one cell, not two).
  `cell_count` therefore returns the closing separator's index and `cell_spans`
  stops there. Date: 2026-12-31.
- Decision: the proof root imports the production scanner and proves separator
  positions only; framing and span ordering are separate lemmas over recorded
  separators. Rationale: the production loop is the executable scanner, and
  framing depends on the row text rather than the loop state, so keeping it out
  of the loop contract keeps the proof finite and the framing reference model
  in tests. Date: 2026-12-31.
- Decision: restore the `compile-time-validation` gate around the parse-failure
  Examples fallback in `io.rs`. Rationale: issue #1140 requires the
  disabled-feature fallback be preserved; with the feature off the parser's
  original error is reported unchanged. `validate_example_table_spans` remains
  unconditional because it only runs on an already successful parse and does
  not replace a parser error. Date: 2026-12-31.
- Decision: replace the parser error only when exactly one recovered block has
  a width mismatch. Rationale: two malformed blocks make the relevant row
  ambiguous, so the parser's error survives. Date: 2026-12-31.

- Decision: integrate on the PR #1110 head as the branch base rather than on
  `main`. Rationale: the issue requires rebasing onto the block-local model
  and PR #1110 is open, not merged. Date: 2026-12-31.
- Decision: place the scanner in `rstest-bdd-patterns` rather than
  `rstest-bdd-macros` or `rstest-bdd-server`. Rationale: both crates already
  depend on `rstest-bdd-patterns`, and the crate holds other shared Gherkin
  helpers such as `find_outline_placeholders`. Date: 2026-12-31.

## Outcomes and retrospective

Implementation is complete on the branch: one shared escape-aware scanner
(`rstest_bdd_patterns::examples`), both macro paths and server indexing
migrated, superseded pipe counting removed, Verus proof root with 29 verified
functions and a seeded negative control registered, and the public API baseline
updated. Full-repository gates that depend on the shared build queue
(`make test`, `make public-api`) could not finish in this environment; the
relevant crates' tests and the workspace build pass. Partial mutation evidence
is recorded above with survivor dispositions; a quiet-host mutation run for the
scanner remains a follow-up.

## Conformance basis

- Issue: <https://github.com/leynos/rstest-bdd/issues/1140>
- Programme tracker: <https://github.com/leynos/rstest-bdd/issues/1134>
- Prerequisite: <https://github.com/leynos/rstest-bdd/pull/1110> and issue
  #1012
- Source snapshot: <https://github.com/leynos/rstest-bdd/issues/1138>
- Coordination: issue #1012 and PR #1110 (block-local headers); issue #1138
  (checked offsets); issue #1141 (substitution plan).
- Governing docs: `docs/users-guide.md`, `docs/rstest-bdd-design.md`,
  `docs/developers-guide.md`, `docs/testing-strategy.md`.

## Verification plan

Obligations and methods:

1. Escape parity across odd and even backslash runs.
   - Method: named `rstest` cases plus `proptest` rendering logical cells with
     independent Gherkin escaping, whitespace, and line endings; compare with
     the pinned `gherkin` parser on accepted rows.
   - Discharge: the proptest passes and a seeded regression is recorded.
2. Strict scan progress and ordered disjoint cell boundaries.
   - Method: Verus proof over the pure scanner kernel; `make verus` must report
     zero errors, with negative controls rejected by `make verus-negative` and
     zero trusted items by `make verus-trust-audit`.
   - Discharge: transcripts in the PR.
3. Adjacent separator count equals logical width under explicit framing.
   - Method: Verus lemma plus proptest.
4. Malformed rows in a later block, lookalikes in comments and DocStrings, and
   unrelated syntax failures.
   - Method: loader regression tests in both `compile-time-validation` feature
     configurations; mutation testing for the scanner and validation branches.
   - Discharge: tests pass, mutants are killed or dispositioned.

Axioms: the pinned `gherkin 0.16` parser is the accepted-row oracle; the
Verus toolchain and Z3 are trusted; line endings are `\n` or `\r\n` as Gherkin
accepts.

## Revision note

Revised 2026-12-31 to record the completed milestones, the framing decision
(comments may contain pipes), the single-malformed-block ambiguity rule,
partial mutation evidence with survivor dispositions, the post-edit focused
test counts, and the environment obstacles to `make test` and `make
public-api`. Remaining work is the draft PR and babysitting to merge.
