# Share step-bounded DocString location and avoid reparsing unchanged feature sources

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE

Branch:
`issue-1139-share-step-bounded-docstring-location-and-avoid-reparsing-unchanged-feature-sources`

Issue: <https://github.com/leynos/rstest-bdd/issues/1139>

Roadmap item: none checked. The work delivers the reusable source-location
portion of
[15.1.3](https://github.com/leynos/rstest-bdd/blob/main/docs/roadmap.md) for
[`#1017`](https://github.com/leynos/rstest-bdd/issues/1017) and hands the
remaining attributed-binding work to it; neither 15.1.3 nor 15.3.1 is marked
complete here.

## Purpose / big picture

Feature DocStrings are currently located by two independent, unbounded
scanners. The procedural macros parse the feature source once to strip media
type annotations for `gherkin` 0.16, reconstruct the source, and then parse it
a second time even when nothing changed
(`crates/rstest-bdd-macros/src/parsing/feature/docstring.rs`,
`crates/rstest-bdd-macros/src/parsing/feature/mod.rs`). The language server's
span scanner (`crates/rstest-bdd-server/src/indexing/feature/docstring.rs`)
starts after the step and keeps scanning past the owning step, scenario or rule
until it finds a closing fence, so a later step's fence can be captured.

After this change:

- one pure module, `rstest_bdd_patterns::docstring`, makes every fence,
  body, annotation and splice decision from a step-bounded byte range;
- the macro loader and the language server both call it, each deriving the
  step's search range from the pinned `gherkin` AST;
- the loader keeps the first parse whenever the source bytes are unchanged
  and only allocates and reparses for a genuine annotation rewrite;
- editor spans stay byte offsets into the original source snapshot and are
  converted to UTF-16 protocol ranges by the existing cached line index.

A developer can observe the behaviour by parsing an annotated DocString through
the loader in a test with a counting parser seam: ordinary features parse once,
annotated features rewrite only the chosen annotation and parse once more. A
negative case whose only closing fence belongs to a later step is rejected
rather than spanned across steps.

## Evidence baseline (at 1bf8d5eab)

- Pinned `gherkin` 0.16 AST: `Step` exposes `span: Span` covering the step
  directive only and `position: LineCol`; `docstring: Option<String>` is
  already dedented, without byte spans. `Background`, `Examples`, `Scenario`,
  `Rule` and `Feature` expose `span` and `position`. `Table` exposes `span`.
  `Feature::parse` accepts source with or without a final newline.
- `gherkin` 0.16's `docstring` rule accepts triple quotes or triple
  backticks, with the rest of the opening line as text, and closes only on the
  same delimiter with `nl_eof()`; `textwrap::dedent` is applied to the enclosed
  slice.
- Macro owner today:
  `crates/rstest-bdd-macros/src/parsing/feature/docstring.rs`
  (`strip_media_type_from_source`, private to `parsing::feature`), called only
  by `parse_and_load_feature` in
  `crates/rstest-bdd-macros/src/parsing/feature/mod.rs`.
- Server owner today:
  `crates/rstest-bdd-server/src/indexing/feature/docstring.rs`
  (`find_docstring_span`, unbounded), called only from
  `index_steps_for_container` in
  `crates/rstest-bdd-server/src/indexing/feature/mod.rs`.
- Issue `#1138` is being implemented concurrently in another session and no
  PR exists yet; the shared snapshot API from it is not available on this
  branch. This work therefore keeps its loader cache holding the source
  snapshot alongside the parsed AST (one read, one snapshot) so that `#1138`
  can reuse it without changing the docstring contract.

## Constraints

- Follow `AGENTS.md`: module and item documentation, files under 400 lines,
  en-GB-oxendict spelling, descriptive assertion messages, no new production
  dependency, Rust floor 1.88.
- Follow ADR-0032: the pure source utility lives in
  `rstest_bdd_patterns::docstring`; AST traversal, I/O and protocol conversion
  stay in adapters. Public attributed bindings, handler signatures and
  caller-owned decoding remain out of scope under `#1017`.
- Preserve the delimiter families (`"""` and ```` ``` ````), comment and
  blank lines before the opener, same-line content (`"""json"""` is body),
  whitespace-only body lines, CRLF, bare-body dedent and annotation handling
  from `#1041` and `#931` (PR `#931` was never merged; `#1041` superseded it).
- Never recover a missing closing delimiter from a later step, Rule, scenario
  or table.
- Return the first parse when source bytes are unchanged.
- No media-type dependency or release gate is added.
- Formatting, check-fmt, lint and tests run sequentially on this worktree.

## Tolerances (exception triggers)

- If a shared-crate export delta needs network access for the public-API gate
  and the gate returns status 2, record the failure and its cause rather than
  editing the pin or the published baseline.
- If the pinned Verus release cannot be run offline in this environment, add
  the proof root and its negative controls, record the local obstacle with its
  exact error, and rely on the `Proofs` workflow as compensating evidence with
  a follow-up note in the ExecPlan.
- If the `400`-line limit forces a split that cannot be done along a cohesion
  boundary, stop and record the function that refuses to split.

## Risks

- **Divergent normalizers.** Two implementations of the annotation grammar
  could drift. Mitigation: the grammar, fence recognition and splice move into
  one production module; independent reference code stays test-only; both
  adapters call the same functions.
- **AST ownership gaps.** `gherkin` gives no DocString span, so a scan could
  stray into a sibling. Mitigation: derive the scan end from the next AST
  element in the same step sequence, the enclosing scenario/rule/feature span,
  the attached table, or end of input; a missing closer inside those bounds is
  an error, never a wider search.
- **Rewrite coordinates.** Rewritten sources have different byte offsets;
  spans must always be reported against the original snapshot. Mitigation: the
  rewrite leaves the opener's prefix intact and removes only the annotation
  bytes; the server never reports offsets into a rewritten buffer, and the
  loader reports DocString locations only from the original snapshot.
- **Indentation semantics.** `gherkin` 0.16 uses `textwrap::dedent`, which
  compares whitespace byte prefixes (mixing tabs and spaces can remove a prefix
  that is not a character prefix). Mitigation: production logic mirrors
  `textwrap` 0.16's byte logic exactly and is tested against the real parser.

## Milestones

### M1: shared bounded DocString source utility in `rstest-bdd-patterns`

Add `pub mod docstring` to `rstest-bdd-patterns` with:

- `Fence` (`TripleQuotes`, `Backticks`), `Delimiter`, `DocStringLocation`
  and `SourceRange`-style accessors;
- fence recognition (`Fence::from_line_start`), closing-line test,
  annotation grammar (`Annotation::from_opener_suffix`), and a bounded scan
  `locate(source, search: Range<usize>) -> Result<Option<LocatedDocString>,
  DocStringScanError>`
  that returns opener/body/closing/content/annotation ranges and indentation;
- `rewrite_annotation(source, location) -> Option<RewrittenSource>` that
  removes only verified annotation bytes and never touches other bytes;
- `dedent(text)` matching `textwrap` 0.16 exactly.

Acceptance: `cargo test -p rstest-bdd-patterns` passes; `make public-api`
reports the new module and the recording in
`tools/public-api/rstest-bdd-patterns.api` is updated with
`make update-public-api` (or the exact obstacle is recorded).

### M2: macro normalization and loader parse-once

Move the macro's DocString module onto the shared utility, derive step bounds
from the AST (`step.span.end` to the next step in the same sequence, the
enclosing container span, the attached table start, or input end), rewrite only
annotated openers, return the first parse when unchanged, cache the source
snapshot with the AST, and add a parser-call counter seam used by tests.

Acceptance: macro unit tests, `docstring_media_type` behavioural test and
trybuild fixture pass; a test proves one parse for an ordinary feature and two
parses (then a zero-parse cache hit) for an annotated feature, and proves
cross-step closer recovery fails.

### M3: language-server bounded spans and protocol ranges

Replace the server's unbounded scanner with the shared utility and AST-derived
bounds; keep spans as byte offsets into the original source snapshot; convert
DocString spans to LSP ranges through the cached line index and add tests for
UTF-16 and CRLF positions. Keep the shared snapshot as the basis for cache hits.

Acceptance: `cargo test -p rstest-bdd-server` passes.

### M4: properties, proofs, mutation evidence and documentation

- `proptest` over fence families, annotations, blank/comment prefixes,
  adjacent steps, missing delimiters, feature and Rule backgrounds, and
  non-ASCII text; compare annotated and bare bodies through the real parser;
  check every reported slice and protocol range against the original snapshot.
- Verus proof root for range and splice invariants over the production
  module, with negative controls; AST ownership is tested separately.
- Focused `cargo-mutants` run over the new module with survivors dispositioned.
- Benchmarks comparing annotated versus ordinary features (test-only
  harness measurement).
- Update design, developers' guide, language-server design, users' guide,
  CHANGELOG and roadmap handoff notes; link results under `#1134`.

Acceptance: all local gates pass, proof and mutation evidence is recorded with
exact commands, and the draft PR is pushed.

## Progress

- [x] Branch renamed, Lody session renamed, session link commented on `#1139`.
- [x] Evidence baseline read (gherkin 0.16 AST and parser, macro/server
      docstring modules, ADR-0032, design §2.8, roadmap 15.1.3/15.3.1).
- [x] M1 shared utility: `rstest_bdd_patterns::docstring` split into
      `mod.rs`, `fence.rs`, `scan.rs` and `locate.rs`; 22 unit tests pass
      (`cargo test -p rstest-bdd-patterns --lib docstring`, 2026-12-31).
      Public-API recording update pending.
- [x] M2 macro loader: shared AST-derived
      `step_searches`/`step_search_in_sequence`
      in `rstest_bdd_patterns::docstring::ast`; macro `docstring.rs` now only
      splices deletion ranges from `locate`; `parse_and_load_feature` parses
      the original source once, rewrites/reparses only when an annotation is
      removed, and caches `Arc<FeatureEntry>` (source snapshot + `Arc<Feature>`)
      with a thread-local parser-call seam. 72 macro feature tests pass
      including parse-count (1 ordinary, 2 annotated, 0 cache hit) and
      cross-step refusal.
- [x] M3 server indexing: `find_docstring_span` removed;
      `index_steps_for_container`
      uses `step_search_in_sequence` + `locate`; `LineContent` inlined into
      `table.rs`; block span keeps the existing closing-line-body coverage.
      25 feature-indexing + 8 docstring diagnostic tests pass including
      UTF-16 range `(3,0,5,9)`.
- [x] M4 proofs: pure kernel
      `crates/rstest-bdd-patterns/src/docstring/kernel.rs`
      (`clamp_to`, `range_bounds`, `ranges_disjoint`, `spliced_len`) imports
      into `verus/docstring_location/main.rs` by `#[path]`; `spec.rs` holds
      the contracts and `witnesses.rs` the non-vacuity lemmas. `make verus`
      reports 43 verified (harness root) and 15 verified (DocString root),
      0 errors; `make verus-negative` rejects and locates N0-N3
      (`n0_probe.rs:14-15`, `n1_kernel.rs:95`, `n2_kernel.rs:163`,
      `n3_kernel.rs:54`); `make verus-trust-audit` audits 12 roots with
      0 trusted items. `scripts/check_docstring_kernel_bridge.py` (registered
      in `make lint`, 11 tests) pins the proof-root import and the exact
      `verus_spec` bodies. The figures in this entry were superseded by the
      CodeScene remediation below (17 + 43 verified; `n1_kernel.rs:88-88`,
      `n2_kernel.rs:188-188`, `n3_kernel.rs:56-56`). The local run satisfies
      `--z3 pinned` through a
      symlink of the sandbox Z3 4.16.0 binary into the git-ignored
      `.cache/z3/4.16.0/z3`; CI installs it with the pinned action.
- [x] M4 properties: `rstest-bdd-patterns/src/docstring/props.rs` covers both
      fence families, legacy annotations and padding, blank/comment prefixes,
      CRLF and LF, non-ASCII text, adjacent steps, missing closers, feature
      and Rule backgrounds and scenarios, annotated/bare equality through the
      real Gherkin parser, and rewrite byte preservation outside the chosen
      annotation (`cargo test -p rstest-bdd-patterns --lib docstring`, 33
      tests pass, 2026-12-31). `rstest-bdd-server/.../docstring_protocol.rs`
      checks the protocol range against the original snapshot for CRLF and
      non-ASCII prefixes (server indexing tests, 26 pass).
- [x] M4 benchmark: `annotated_and_ordinary_features_parse_at_comparable_cost`
      in the macro docstring tests mirrors the loader (ordinary: one parse;
      annotated: parse, rewrite, re-parse) and printed 200 ordinary loads in
      10,444 us against 200 annotated loads in 19,778 us on this host, with
      the parse counts in `an_unchanged_source_is_parsed_once` and
      `an_annotated_source_is_parsed_twice_and_cached` (1/2/0).
- [x] M4 mutation evidence. A full scoped `cargo-mutants` 27.1.0 sweep
      (`-f` over `docstring/{mod,locate,scan,fence,ast,splice}.rs`, 220 mutants)
      was aborted after the first result: each mutant rebuilds the package
      behind the shared compile-admission queue (146 s build + 2 s test for
      one mutant on this contended host), so 220 mutants are impractical here.
      The first result was a real gap and is fixed: `DocStringScanError`'s
      `Display` was untested; `scan_error_display_names_the_problem` now pins
      every variant's message. Manual compiling mutations (each applied to
      the file, the targeted `docstring` tests run, the file restored) gave:
      KILLED — `range_within` dropping `start >= outer.start`; `Fence::closes`
      always true; `find_closing` ignoring the fence family; `rewrite` dropping
      the prefix before the annotation; `splice_removals` skipping sorting;
      `splice_removals` skipping the disjointness check; `step_search`
      returning an empty range; `locate` skipping range validation; `locate`
      not resuming at the line start (after strengthening the mid-directive
      fixture); `clamp_to` using `<`; `range_bounds` ignoring the table start;
      `range_bounds` skipping the `start > end` raise; `ranges_disjoint`
      rejecting touching ranges; `spliced_len` over-counting a width.
      Equivalent/redundant — `locate`'s `search.end > source.len()` clause
      (removed with an explanatory comment: the window lookup already rejects
      a past-the-end end).
- [x] M4 local gates (2026-12-31, head `c0ee99747`, each run sequentially
      and logged under `/tmp`): `make check-fmt` (exit 0),
      `make markdownlint` (which runs `spelling`, exit 0),
      `make lint-python` (exit 0), `uv run --python 3.14 pytest scripts/tests`
      (1044 passed), the eight `scripts/check_*.py` checks (exit 0),
      `cargo clippy --all-features` on `rstest-bdd-patterns`,
      `rstest-bdd-macros` and `rstest-bdd-server` (exit 0; Clippy was not
      re-run on the whole workspace because the compile-admission queue was
      saturated), `RUSTDOCFLAGS="--cfg docsrs -D warnings" cargo doc
      --workspace --no-deps` (exit 0), and the targeted test runs recorded
      above. The full `make test` and the Whitaker Dylint suite are left to
      the PR's CI workflows: the shared compile-admission queue made a full
      workspace nextest run impractical in this session, and the sandbox's
      Whitaker installer has flipped between the released and experimental
      suites (the `Proofs` workflow re-runs the Verus root). `make public-api`
      timed out in the queue; the recording was generated with the pinned
      `cargo +nightly-2026-08-07 public-api -p rstest-bdd-patterns
      --all-features` and verified equal with `compare_surfaces`.
- [x] Draft PR `#1160` pushed, with the `#1134` evidence comment posted
      (`#issuecomment-8248548770`) and the first `coderabbit review --agent`
      pass triaged. Accepted fixes: `locate` doc examples now start at the
      directive line (they previously started at the fence, which
      `resume_line_start` skips) and truncate before the closer;
      `Fence::from_opening_line` strips a terminal CRLF/LF as its contract
      promises, with an edge test; `parse_opening` is bounded by
      `search.end`, so a truncated opening line cannot read an unseen suffix
      (edge test); `splice_removals` rejects offsets inside a character and
      propagates slice failures (kernel test); the bridge checker requires
      each kernel function at top level (conditional-module regression
      test); the loader tests no longer clear the process-wide feature cache
      (unique temporary directories isolate the cache keys) and
      `clear_feature_cache` is removed; the protocol property derives the
      expected block from the generated parts, independently of `doc.span`;
      the ExecPlan acceptance wording states one parse for an ordinary
      feature and two for an annotated one.
      Refuted: the claim that the `.expect(...)` calls in `props.rs` fail
      `expect_used` outside test bodies; `allow-expect-in-tests = true` is
      honoured for `proptest` blocks as well, and Clippy passes on the crate.
      Second pass: the bridge checker counted braces inside string and
      character literals, so a valid top-level kernel containing `"{` would
      have been refused as nested; it now counts braces over
      `rust_source_blanking.code_only` (comments and literals blanked with
      offsets preserved) and a regression test covers `"{"`, `"{}"`,
      `'{'`, raw strings and lifetimes (13 bridge tests pass; reverting to
      the raw text fails the new test). Third pass: `strip_comments` in
      `scripts/verus_kernel_bridge_declarations.py` started comments inside
      string and character literals, so a literal containing `//` could hide
      an enclosing module's braces from the scope checks; it now skips
      string, raw-string and character literals (lifetimes stay code) and a
      regression test pins that a URL literal does not hide a nested kernel
      import (35 bridge tests pass; disabling the literal skip fails it).
- [x] CodeScene remediation (fourth CodeRabbit pass had zero findings; the
      CodeScene PR check flagged `ranges_disjoint` in `kernel.rs` and its
      negative controls as Bumpy Road, plus advisory argument-count and
      complexity findings in the new code). `ranges_disjoint` now calls
      `pair_starts_after_previous` and `pair_does_not_overlap`, each with a
      Verus-spec'd contract (17 + 43 verified; negative controls regenerated
      and located at `n1_kernel.rs:88-88`, `n2_kernel.rs:188-188`,
      `n3_kernel.rs:56-56`; trust audit 12 roots, 0 trusted items).
      `range_bounds` takes a `StepBounds` tuple alias instead of five
      arguments because Verus cannot spec a struct declared outside
      `verus!`. `same_line_closing` derives its opener end from the
      `OpeningLine`; the protocol property's `feature` helper takes a
      `Features` struct; `_declared_kernel_path` is split into
      `_kernel_import_match`, `_unconditional_path_attribute` and a shared
      `_require`; the bridge helper's literal scanning is split into
      `_quoted_end`, `_raw_string_end` and a flat `strip_comments` loop.
      Every flagged file scores 10.0 under `cs review`.
- [x] M4 docs publication and PR: design §2.8, developers' guide,
      language-server design, users' guide, CHANGELOG, roadmap handoff notes
      and the `rstest-bdd-patterns` public-API recording updated; draft PR
      `#1160` published, its CI green on `c78dcf8a0` (`build-test` Linux and
      both Windows lanes, `lint`, `published-gpui`, `MSRV` 1.88/1.89,
      `Verus proofs`, `CodeScene Code Health Review (main)` success), and the
      `#1134` evidence comment posted.

## Surprises & discoveries

- PR `#931` ("Strip docstring media types before dedenting") is still open
  and unmerged; `#1041` (merged as `a9b9ae455`) implemented the source-level
  rewrite instead. The criteria mentioning `#931` are therefore satisfied by
  `#1041`'s behaviour tests.
- `gherkin` 0.16's `Step::span` ends at the step directive line (excluding
  its line ending) and excludes any DocString or table; the AST has no
  DocString span.
- `gherkin` 0.16 accepts a Table alongside a DocString
  (`d:docstring()? t:table()?`) and permits comments/blank lines between the
  step line and the opener.
- `Scenario::span` is produced after `description()?`, `steps()?` and
  `examples()*`; it stops at the last step directive, so a scenario's DocString
  lies *after* `scenario.span.end`. The only AST-derived outer bound for a
  scenario's last step is therefore the next step anywhere in the feature or
  the source length. `Background::span` does include its last step's DocString
  (verified in the gherkin parser rule), so the next scenario/rule/background
  start bounds backgrounds.
- The pinned `gherkin` parser's `nl_eof() _` tail can consume the next
  line's indentation, so a container span may end a few whitespace bytes past
  the next element's line start. It never reaches the next element's keyword,
  and whitespace alone cannot open a DocString.
- The server's indexed `IndexedDocstring.value` for `"""json` is
  `"json\n      body\n"`: `gherkin` dedents with the annotation at column zero,
  so the body keeps its indentation. The contract keeps that value.
- `rstest_bdd_patterns::docstring::locate` now resumes at the first line start
  after an interior `search.start` (guided by the preceding byte), so callers
  may pass `step.span.end` directly.
- Previously `locate` started scanning at the first
  non-blank, non-comment line inside the supplied range. The range handed to it
  may therefore start at `step.span.end` (inside the directive line); the
  window's first line is then a non-trivia statement and `locate` rejects it
  with `UnexpectedStatement`. Callers derive the range start by moving from
  `step.span.end` to the next line (the tail of the directive line has only
  optional spaces/tabs after the value, per `step()` in the parser).

## Decision log

- D1: Keep the rewrite semantics of `#1041` (annotation grammar: optional
  ASCII whitespace, one token `[A-Za-z0-9][A-Za-z0-9.+_-/]*`, optional
  whitespace, optional `;` parameters; multiline openers only). This keeps the
  documented "everything after the first `;` is removed" contract.
- D2: Step search bounds start after the step's line ending (or at the end
  of `step.span`) and end at the first of: the attached table's start, the next
  step's `span.start` in the same step sequence, the enclosing
  scenario/rule/feature `span.end`, or the source length.
- D3: The loader caches `Arc<FeatureEntry>` holding the read source and
  the parsed AST, shared by canonical and requested aliases, so cache hits
  reuse the same snapshot. `#1138` can extend the entry type without changing
  the call sites.

## Outcomes & retrospective

`rstest_bdd_patterns::docstring` is the single production owner of DocString
fence, body, annotation and splice decisions, bounded by the owning step's
`gherkin` 0.16 AST range (`step_search` / `step_search_in_sequence` /
`step_searches`). The macro loader splices only the located annotation deletion
ranges, keeps the first parse when the source bytes are unchanged, and caches
`Arc<FeatureEntry>` (source snapshot and AST) for both path aliases; the
language server's unbounded `find_docstring_span` is removed and the server
reports original-source block spans through the cached line index. Legacy
`#1041`/`#931` behaviour — both fence families, comment and blank prefixes,
same-line content, whitespace-only body lines, CRLF, bare-body dedent and the
annotation grammar — is preserved and covered by the parser-differential
property tests and the protocol-range property test. A missing closer inside
the step's range is an error and is never recovered from a later step.

The pure arithmetic kernel (`clamp_to`, `range_bounds`, `ranges_disjoint`,
`spliced_len`) is Verus-verified over the production file through the bridge
checker, with four negative controls and a zero-trusted-item audit; AST
ownership is covered separately by macro and server tests. Mutation evidence
was collected with manual compiling mutations because a 220-mutant sweep on
this contended host was impractical; the one surviving gap it exposed (untested
error `Display` messages) was closed. Hosted CI supplied the full workspace
`make test`, lint and Dylint runs that the shared compile-admission queue made
impractical locally. Attributed bindings, handler signatures and caller-owned
decoding remain with `#1017` and ADR-0032.

Verification boundary and assumptions. The Verus claims range over the pure
kernel only: arbitrary `usize` inputs to `clamp_to`, `range_bounds`,
`ranges_disjoint` and `spliced_len`, with `usize` cast to mathematical `int` so
arithmetic cannot overflow. Scanner progress within the supplied range,
delimiter-family agreement and byte preservation outside the chosen annotation
are established by the `proptest` suites, the edge and unit tests, and the 14
compiled manual mutations rather than by a Verus proof of the scanner loop. The
AST offsets are assumed to describe the source snapshot handed to `locate`
(they come from `gherkin::Feature::parse` of that same text, or from a
fixture); a mismatched pair is reported as `InvalidRange` or
`UnexpectedStatement` by the existing range checks.

Outstanding claims:

- Full scoped `cargo-mutants` sweep (220 mutants). Obstacle: each mutant
  rebuilds the package behind the shared compile-admission queue (146 s build
  plus 2 s test for one mutant on this host). Compensating evidence: the 14
  compiled manual mutations, the four seeded Verus negative controls, and the
  property suites. Follow-up: rerun `cargo-mutants 27.1.0 -f` over
  `crates/rstest-bdd-patterns/src/docstring/{mod,locate,scan,fence,ast,splice}.rs`
  on an uncontended host.
- Local workspace `make test`, the Whitaker Dylint suite and `make public-api`.
  Obstacle: the same shared queue made a full workspace nextest run impractical
  in this session, and the sandbox's Whitaker installer flipped between the
  released and experimental suites. Compensating evidence: hosted CI runs
  `build-test` (Linux and both Windows lanes), `lint` including Dylint,
  `Verus proofs` and `published-gpui` on this head; the generated public-API
  recording was verified equal with `compare_surfaces`. Follow-up: none; CI is
  the repository's own gate for these.

## Conformance basis

- Issue `#1139` acceptance criteria and coding plan; programmer trackers
  `#1134` (NIH reduction programme) verification and compatibility criteria.
- ADR-0032 and design §2.8.3, §2.8.7.
- Pinned `gherkin` 0.16 `src/parser.rs` (docstring rule) and `textwrap`
  0.16 `src/indentation.rs` (`dedent`).

## Verification plan

Run, sequentially and logged under `/tmp`:

1. `cargo fmt` (nightly) on changed files, `make check-fmt`.
2. Unit and property tests per crate, then the full `make test`.
3. `make lint`, `make typecheck`.
4. `make public-api` (or `make update-public-api` for the reviewed delta).
5. `make verus`, `make verus-negative`, `make verus-trust-audit`.
6. Focused `cargo-mutants` on the production DocString module.
7. `coderabbit review --agent` after each milestone and before pushing.

## Revision note

- 2026-12-31: Closed the plan after M4. The header now reads
  `Status: COMPLETE`, the M4 docs/publication checkbox is ticked with the
  hosted CI evidence, the superseded proof figures in the M4 proofs entry point
  at the CodeScene remediation entry that replaced them, and
  `Outcomes & retrospective` records the delivered behaviour, proof and
  mutation evidence, and the hostile-host limitations. No remaining work:
  attributed bindings, handler signatures and caller-owned decoding stay with
  `#1017` and ADR-0032.

- 2026-12-31 (later): Recorded the verification boundary, the AST-source
  assumption and the two outstanding claims with their obstacle, compensating
  evidence and follow-up in `Outcomes & retrospective`; corrected the
  `Step::span` description in `docs/rstest-bdd-design.md` and
  `docs/developers-guide.md` (the span ends at the end of the step line, before
  its line ending) and removed a duplicated sentence from the developers'
  guide. No implementation change.
