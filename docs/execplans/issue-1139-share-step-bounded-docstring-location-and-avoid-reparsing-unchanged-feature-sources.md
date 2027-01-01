# Share step-bounded DocString location and avoid reparsing unchanged feature sources

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE (milestones M1-M4 delivered; the recorded outstanding claims
are accepted under the issue's outstanding-claim clause and the approved coding
plan's deferral of `#1138` and `#1147`)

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
negative case whose only closing fence lies outside the step's parsed
AST-derived range, in a separate parsed step, is rejected rather than spanned
across steps. The guarantee is bounded by the parsed range rather than by
author intent: the pinned parser may absorb a directive-looking line into the
DocString body until it finds a fence, and that fence then lies inside the
step's parsed range (see `Outcomes & retrospective`).

## Evidence baseline (at 1bf8d5eab)

- Pinned `gherkin` 0.16 AST: `Step` exposes `span: Span` covering the step
  directive only and `position: LineCol`; `docstring: Option<String>` is
  already dedented, without byte spans. `Background`, `Examples`, `Scenario`,
  `Rule` and `Feature` expose `span` and `position`. `Table` exposes `span`.
  `Feature::parse` accepts source with or without a final newline.
- `gherkin` 0.16's `docstring` rule accepts triple quotes or triple
  backticks, with the rest of the opening line as text, and closes at the first
  occurrence of the same delimiter after the opener (even after body text on a
  line, or on the opener line) followed by `nl_eof()`: spaces or tabs, an
  optional `#` comment and a line ending or the source end. `textwrap::dedent`
  is applied to the raw slice between the two fence runs.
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
- Issue `#1138` is being implemented concurrently in another session; at plan
  time no PR existed yet, and at this revision its draft PR `#1173` is still in
  another session, so the shared snapshot API from it is not available on this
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
- Never recover a missing closing delimiter from a fence outside the owning
  step's parsed AST-derived range (a separate parsed step, Rule, scenario or
  table). The pinned parser may absorb a directive-looking line into the
  DocString body before deriving that range, so the guarantee is bounded by the
  parsed range, not by author intent.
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
- `dedent(text)` matching `textwrap` 0.16 exactly. (Superseded by D4: the
  pinned parser applies `textwrap::dedent` itself, so the utility exposes the
  raw `content` slice the parser dedents and a test-only independent oracle
  mirrors that algorithm.)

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
- [x] M4 benchmark:
      `annotated_large_and_cached_features_parse_at_comparable_cost`
      in the macro docstring tests mirrors the loader (ordinary: one parse;
      annotated: parse, rewrite, re-parse) and printed 200 ordinary loads in
      10,444 us against 200 annotated loads in 19,778 us on this host, with
      the parse counts in `an_unchanged_source_is_parsed_once` and
      `an_annotated_source_is_parsed_twice_and_cached` (1/2/0). The ignored
      `benchmark_docstring_load` adds the in-memory cold parse and
      normalization timings and the comparison against `1bf8d5eab` recorded in
      `Outcomes & retrospective`.
- [x] M4 mutation evidence. The initial scoped `cargo-mutants` 27.1.0 sweep
      (`-f` over the DocString files) was aborted on a cold queue (146 s build
      + 2 s test for one mutant on this contended host). In-place runs on a
      warm target (`--in-place --package rstest-bdd-patterns --test-package
      rstest-bdd-patterns --all-features`, `--baseline skip`, about 73 s per
      mutant) completed all 275 mutants across `docstring/fence.rs` (5
      mutants: 3 caught, 2 unviable), `docstring/mod.rs` plus
      `docstring/locate.rs` (56 mutants: 34 caught, 16 unviable, 6 missed; the
      four real gaps the missed mutants exposed are covered by new tests and
      the rerun caught five of the six, with the sixth an equivalent mutant,
      below), `docstring/ast.rs`, `docstring/splice.rs` and
      `docstring/scan/newline.rs` (72 mutants: 36 caught, 20 unviable, 16
      missed; new tests for sequence indexing and the CR/LF shapes caught the
      rerun's real survivors, leaving the four equivalents below),
      `docstring/kernel.rs` (38 mutants: 35 caught, 1 missed, 2 timeouts) and
      `docstring/scan.rs` (104 mutants: 76 caught, 13 unviable, 7 missed,
      8 timeouts). After the follow-up reruns the totals are 207 caught, 51
      unviable, 7 equivalent survivors and 10 non-terminating timeouts out of
      275. The equivalent survivors are: `locate.rs` `resume_line_start`'s
      `start + index + 1` → `start + index * 1`; the three `splice_removals`
      `||` → `&&` mutants at lines 33-35 (each leaves the range rejected by
      `ranges_disjoint` or a later `source.get(...)?`, which returns `None`
      for an out-of-bounds, inverted or non-boundary range);
      `scan/newline.rs` `cr_line_ending` returning `None` (the comment scan
      advances past the CR and finds the same LF or range end); `kernel.rs`
      `range_bounds` `>` → `>=` (when `start == end` the assignment is a
      no-op); and `scan.rs` `newline_ending` `index > 0` → `index >= 0`
      (because `index` is the offset of the `\n`, the byte before it cannot be
      `\r`). The two kernel timeouts are `+=` → `*=` loop mutations in
      `ranges_disjoint` and `spliced_len` that never terminate. Six of the
      seven scan survivors were real gaps now pinned by tests in
      `docstring/tests/scan.rs` and caught on rerun: all three `&&` clauses of
      `range_within`'s bounds check (mutating any to `||` accepts a range that
      escapes the outer bounds or splits a character), `next_body_position`'s
      `inside && next <= search_end` (a cursor inside a character and a range
      ending before the next character), and `tag_follower_len`'s
      `leading > 0` and `tag_char` clauses (a body closed by a directly
      attached `@tag` and by a non-tag space-`xy` tail). The
      seventh (`newline_ending` `index > 0` → `index >= 0`) is equivalent
      because `index` is the offset of the `\n`, so at `index == 0` the
      preceding byte cannot be `\r`. The eight scan timeouts are non-terminating
      mutations (`lines`'s `offset >= text.len()` guard and its `+ 1` offset
      arithmetic, and `next_body_position`'s cursor step and resume check) that
      loop instead of failing. The first aborted result was also a real gap
      and is fixed:
      `DocStringScanError`'s `Display` was untested;
      `scan_error_display_names_the_problem` now pins every variant's message.
      Manual compiling mutations (each applied to the file, the targeted
      `docstring` tests run, the file restored) gave:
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

- [x] Scanner follow-up (2026-12-31, second CodeRabbit assessment reply
      `8258999708`). Implemented:
      - **Same-line follower after a closing fence.** A probe against the
        pinned parser confirmed that `body""" And another step`,
        `"""` followed by `| a |`, and an own-line closer followed by
        `And another step` all parse; `nl_eof()` consumes the separating space
        or tab without a newline, so the next step/table starts on the closing
        line and the AST search range ends there. `close_at` now accepts a
        closing tail that is only spaces/tabs up to a range end that is not the
        source end (the parser can consume that run now and finish later), while
        a range ending directly after the fence, inside a comment or after a
        bare CR still reports `MissingClosingFence`. Tests cover both fence
        families for a next step, an own-line closer before a step, and a table
        (block ends at the follower start); the macro loader rewrites
        `CLOSER_BEFORE_NEXT_STEP_SOURCE` and `CLOSER_BEFORE_TABLE_SOURCE`;
        the server bounds those blocks at the follower; a property compares the
        same-line-following-step shape with the parser.
      - **Range-bounded comment lookahead.** `match_nl` now requires
        `comment_start < limit` before reading `#`, so a `#` at the range end
        is never inspected; a range ending immediately before `#` is pinned by
        `a_range_ending_before_the_hash_does_not_read_the_comment` and the
        direct `match_nl_never_reads_a_hash_at_the_limit` test.
      - **Linear whitespace scan.** `NewlineMatch::NoMatch` now carries the end
        of the leading space/tab run and `find_closing` jumps there in one
        step, so a long whitespace run is scanned once; a direct skip test and a
        500,000-space `locate` timing case replace the quadratic rescan.
      - **Parser parity check requested.** The pinned parser rejects trailing
        text after every closing shape for both fence families
        (`the_parser_rejects_trailing_text_after_each_closing_shape`).
      - **Verification on the follow-up.** `cargo test -p
        rstest-bdd-patterns --lib --all-features docstring` passed 94 tests
        after the follower scrub; `cargo test -p rstest-bdd-macros --lib
        --all-features parsing::feature::docstring` passed 55 (47 with default
        features); `cargo test -p
        rstest-bdd-server --lib --all-features indexing::feature` passed 36
        (including the same-line and tag follower cases); `cargo clippy -p
        rstest-bdd-patterns -p rstest-bdd-macros -p rstest-bdd-server
        --all-targets --all-features -- -D warnings` was clean; `cargo fmt
        --all -- --check`, `mdtablefix --check`, markdownlint (0 issues), `make
        spelling`, `scripts/check_rs_file_lengths.py`, and local `cs review`
        (10.0 on every changed Rust file) passed. The public-API recording was
        refreshed with `scenario_step_limit` (one new exported function).

- [x] Assessment follow-up (2026-12-31, after three CodeRabbit assessments
      returned not-clear/qualified). Implemented:
      - **Fallibility in the macro loader.** `StripError` names a parse error,
        a bounded-scan error (`Locate`), an AST/source mismatch
        (`LocateMismatch`) and a refused splice (`SpliceFailed`);
        `rewrite_source_if_needed` returns `Result<Option<String>, StripError>`
        and `parse_and_load_feature` reports it through `docstring_diagnostic`
        naming the feature path. Loader tests now drive every arm: a source cut
        before the closer and a first fence with trailing text reach `Locate`
        (wrapping `MissingClosingFence` and `InvalidClosingFence`), a step span
        beyond the source and an AST DocString without an opener reach
        `LocateMismatch`, and a cloned background step overlapping a scenario
        reaches `SpliceFailed`; each asserts the rendered diagnostic names the
        path.
      - **Parser-faithful closing fence.** `find_closing` now mirrors
        `gherkin` 0.16's `nl()`/`nl_eof()` rule: the first matching fence after
        the opener closes the block even after body text (`body"""`) or on the
        opener line, and only when the rest of its line is spaces/tabs, an
        optional `#` comment and a line ending (or the source end). A fence in
        a blank/comment line is body text. A first fence with other trailing
        text reports the new `DocStringScanError::InvalidClosingFence` instead
        of searching for a later fence. `Fence::closes` and the separate
        same-line path are removed.
      - **Content contract.** `LocatedDocString.content` is the raw slice
        between the fence runs (`opener.end..closer.start`), the exact input to
        `textwrap::dedent`; `block` still covers the opening line through the
        closing line body (including trailing comment) excluding its ending.
        Pinned by a test-only independent dedent oracle against the real parser.
      - **Tests.** `tests/closing.rs` (both fence families × after-body,
        comment closer, same-line comment, EOF without newline, invalid closer,
        comment-line fence, CRLF) and `props/closing.rs` (parser-differential
        invalid-closer property); macro parser-differential closing-shape cases
        and loader alias/cache tests; server closing-shape, missing-span error
        mapping, invalid-closer and save-refreshes-snapshot tests; the protocol
        property now computes independent UTF-16 positions with astral
        characters and all closing forms; `props/builder.rs` computes expected
        ranges for every closing shape and astral body.
      - **Benchmark.** `tests/loader_bench.rs` (split out of `tests/loader.rs`
        to keep both under 400 lines) holds
        `annotated_large_and_cached_features_parse_at_comparable_cost`: 1-step
        and 60-step annotated/ordinary loads through the production
        `parse_and_load_feature` on fresh files (asserting the parser call
        counts) and a warm-cache load with zero parser calls. The earlier
        timing test re-implemented the loader; it now lives only in the bench
        and calls production.
      - **Proof scope.** `kernel.rs` docs now state that the postconditions do
        not prove caller source bounds or UTF-8 boundaries; `splice_removals`
        keeps those checks. `witnesses.rs` adds negative witnesses (inverted
        range, overlapping pair), written with inline literal sequences because
        `by (compute)` over a local `seq!` binding recursed past the maximum
        depth on `removed_prefix`. `make verus
        VERUS_PROOF_FILES=verus/docstring_location/main.rs` reports 19
        verified, 0 errors (the two new witnesses added to the previous 17).
        Developers' guide and repository layout name the second proof root,
        its controls, and the bridge's limits; the language-server design and
        user guide mention the closing-fence rule.
      - **Plan changes.** M1 `dedent` export superseded by D4; stale
        `Scenario::span` and mid-directive `locate` notes corrected; `#1138`
        and scanner-proof non-claims recorded as outstanding claims.
- [x] Scanner follow-up (2026-12-31, after CodeRabbit reply `8258999708`)
      addressed the three remaining scanner findings: the same-line follower
      acceptance (D7), the bounded comment lookahead and the linear whitespace
      skip (D8), with parser-differential, range-boundary and scaling tests and
      both consumer tests. The shared `#1138` integration and the Verus scope
      limits remain recorded outstanding claims; the scanner loop is still
      covered by properties and tests rather than a Verus proof.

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
  `examples()*`, so it ends *after* the last step's DocString and table.
  `Background::span` likewise includes its last step's DocString. Both spans
  therefore bound their own last step; the earlier note that `Scenario::span`
  stops at the directive was wrong and is corrected here. The parser's
  `nl_eof() _` tail can still consume the next line's indentation, so a
  container span may end a few whitespace bytes past the next element's line
  start; it never reaches the next element's keyword.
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
- The earlier note that `locate` rejects a range starting inside the
  directive line is superseded: `locate` resumes at the first line start after
  an interior `search.start` (guided by the preceding byte), so callers pass
  `step.span.end` directly. `resume_line_start` is pinned by the mid-directive
  edge test.
- The pinned `gherkin` 0.16 closing-fence rule was probed directly (a scratch
  crate against the pinned dependency) and is not line-anchored: the first
  matching fence after the opener closes the block even after body text
  (`body"""`), provided the rest of its line is spaces/tabs, an optional `#`
  comment and a line ending or EOF. A fence inside a blank or comment line is
  consumed by `nl()` as body text. A fence followed by other text makes the
  parser reject the DocString, and a later fence is never recovered. The
  scanner now mirrors this rule and reports `InvalidClosingFence` for the first
  invalid candidate.
- The parser's `nl_eof()` also accepts spaces or tabs with no line ending, so
  `body""" And another step`, `body""" | a |` and an own-line
  `""" And another step` all parse with the follower on the closing line. The
  AST search range ends at the follower's keyword, after the separating space;
  the scanner therefore treats a tail of spaces/tabs up to a mid-source range
  end as a complete closing line, and rejects only a tail with non-space text,
  a comment cut before its line ending, a bare CR at the range end, or an empty
  tail. Directly after the fence with no tail a range cut at the fence start
  still reports a missing fence (the parser could not have terminated the line
  yet).
- `match_nl` previously read `source.as_bytes().get(limit)` after its space
  lookahead reached `limit`, so a `#` at the range end could start a comment
  scan outside the range; the guard now requires `comment_start < limit` first.
  Its whitespace lookahead also rescanned the remaining run at every cursor;
  `NewlineMatch::NoMatch` now returns the run end and `find_closing` skips to
  it directly.

- A second scrub found two further shapes the parser accepts but the
  first same-line-follower rule rejected: a scenario outline's `Examples:`
  keyword on the closing line (`body""" Examples:`), and a tag list between the
  closing fence and `Examples:`, a following scenario or a rule
  (`body""" @tag`). Both follow from `nl_eof()` accepting a bare space and the
  outer grammar reading `@tag` or `Examples:`. The first is handled by bounding
  a scenario's last step at the first `Examples` keyword
  (`scenario_step_limit`); the second by accepting a whitespace-separated tag
  list at a mid-source range end as a follower and ending `block` before it.
  `a_same_line_closer_may_precede_an_inline_examples_keyword` and the tag
  follower tests pin both; a scenario's own `span.end` otherwise lets a missing
  closer scan into the examples table.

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
- D4: Do not export a `dedent` function (the M1 plan requested one). The
  pinned `gherkin` 0.16 parser applies `textwrap::dedent` to the raw slice
  between the fence runs itself; exporting a copy would be a second production
  owner of the same decision. The utility instead exposes `content` as exactly
  that raw slice (`opener.end..closer.start`) and tests assert it dedents to
  the parser's value through a test-only independent oracle.
- D5: `LocatedDocString.content` means the raw body between fence runs (the
  `textwrap::dedent` input), not the opener-line-end to closing-line-start span;
  `block` still covers the opening line through the closing line body
  excluding its ending. Both are pinned by parser-differential tests for the
  own-line, after-body and commented closing forms.
- D6: The scanner mirrors the pinned parser's `nl()`/`nl_eof()` closing rule
  and reports `DocStringScanError::InvalidClosingFence { offset, fence }` for a
  first closing candidate with non-comment trailing text. The adapter maps the
  new variant through the same diagnostic boundary.
- D7: A range ending at a run of spaces/tabs after the closing fence (with no
  line ending) is a complete closing body, because the parser's `nl_eof()` can
  consume that run and the next AST element may start at the range end on the
  same line. `block` ends at the range end; `content` ends at the closer. A
  range ending directly after the fence, inside a comment, or after a bare CR
  remains `MissingClosingFence`.
- D8: `NewlineMatch` carries a resume offset so `find_closing` skips a leading
  space/tab run in one step, keeping the no-match scan linear; the comment
  lookahead is clamped to `comment_start < limit` so no byte at or past the
  supplied range is read.
- D9: A scenario's last step search is bounded at its first `Examples`
  keyword (`scenario_step_limit`), because `Scenario::span` covers the examples
  table and a missing closer would otherwise scan into table rows. At a
  mid-source range end a whitespace-separated tag list after the closing fence
  (`@tag`, then `Examples:`, a scenario or a rule) is a same-line follower
  accepted by `nl_eof()`; `block` ends before the tags.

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
the step's AST-derived range is an error and is never recovered from a later
step; the pinned parser may absorb a directive-looking line into the body
before deriving that range, so the guarantee is bounded by the parsed range.

The pure arithmetic kernel (`clamp_to`, `range_bounds`, `ranges_disjoint`,
`spliced_len`) is Verus-verified over the production file through the bridge
checker, with four negative controls and a zero-trusted-item audit; AST
ownership is covered separately by macro and server tests. Mutation evidence
comes from in-place `cargo-mutants` 27.1.0 sweeps over every production
DocString module (275 mutants: `fence.rs` 5, `mod.rs` + `locate.rs` 56,
`ast.rs` + `splice.rs` + `scan/newline.rs` 72, `kernel.rs` 38, `scan.rs` 104;
an earlier manual set of 14 compiling mutations is retained as corroboration).
The survivors that exposed real gaps (untested error `Display` messages, empty
ranges, the column-zero closer, sequence indexing, each `splice_removals` range
clause, CR/LF shapes, `range_within` bounds and the tag-follower tail) are
covered by new tests and caught on rerun; the remaining survivors are recorded
below as equivalents or non-terminating timeouts. Hosted CI supplied the full
workspace `make test`, lint and Dylint runs that the shared compile-admission
queue made impractical locally. Attributed bindings, handler signatures and
caller-owned decoding remain with `#1017` and ADR-0032.

Verification boundary and assumptions. The Verus claims range over the pure
kernel only: arbitrary `usize` inputs to `clamp_to`, `range_bounds`,
`ranges_disjoint` and `spliced_len`, with `usize` cast to mathematical `int` so
arithmetic cannot overflow. Scanner progress within the supplied range,
delimiter-family agreement and byte preservation outside the chosen annotation
are established by the `proptest` suites, the edge and unit tests, and the
in-place mutation sweeps rather than by a Verus proof of the scanner loop. The
AST offsets are assumed to describe the source snapshot handed to `locate`
(they come from `gherkin::Feature::parse` of that same text, or from a
fixture); a mismatched pair is reported as `InvalidRange` or
`UnexpectedStatement` by the existing range checks.

Outstanding claims. Decision (2027-01-01): these claims are accepted as the
issue's own verification clause permits ("Record assumptions, bounds and any
outstanding claim with its obstacle, compensating evidence and follow-up") and
as the approved coding plan
([comment `8237042379`](https://github.com/leynos/rstest-bdd/issues/1139#issuecomment-8237042379))
states: "`#1138` and `#1147` are open; this plan uses their snapshot and proof
registration work without duplicating it", "wire both callers after the
snapshot contract is available", and "record any production claim that remains
open". The plan's own M1-M4 milestones are complete; the items below name the
follow-ups that stay open with their owning issues.

- Local workspace `make test`, the Whitaker Dylint suite and `make public-api`.
  Obstacle: the same shared queue made a full workspace nextest run impractical
  in this session, and the sandbox's Whitaker installer flipped between the
  released and experimental suites. Compensating evidence: hosted CI runs
  `build-test` (Linux and both Windows lanes), `lint` including Dylint,
  `Verus proofs` and `published-gpui` on this head; the generated public-API
  recording was verified equal with `compare_surfaces`. Follow-up: none; CI is
  the repository's own gate for these.
- `#1138` shared-snapshot integration. Obstacle: `#1138` ("Bound feature reads
  and retain one source snapshot for parsing, indexing and spans") is still
  open and its draft PR `#1173` is in another session, so its shared API is not
  on this branch; the macro loader retains its own `Arc<FeatureEntry>` (source
  snapshot plus `Arc<Feature>`) so a hit reuses both, and the server indexes
  each saved document's own normalized buffer. Compensating evidence:
  `cache_aliases_share_one_snapshot_and_ast` proves a symlink spelling and its
  canonical target share one cache entry, AST and snapshot without re-reading
  or re-parsing (the target is removed before the second load); server save
  tests prove a replacement document refreshes the snapshot and its spans.
  Follow-up: adopt the `#1138` snapshot contract in the loader and server when
  it lands; this ExecPlan does not claim `#1138` delivered.
- Scanner progress, delimiter-family agreement and byte preservation are not
  Verus-proved (the Verus root covers only the pure arithmetic kernel).
  Obstacle: the scanner is a string loop over `&str` with no small integer
  kernel; proving it would need a byte-slice model and a proof of the parser's
  `nl()` rule, and the approved coding plan assigns the executable-scanner
  root's production linkage to `#1147` (still open; the plan's Task 3 says
  "record any production claim that remains open"). Compensating evidence:
  `proptest` suites over both fence families, closing shapes, CRLF/LF,
  annotations and astral text; parser-differential unit tests for every closing
  shape; byte-preservation assertions on rewrite and splice; the in-place
  mutation sweeps (275 mutants, with every real survivor now pinned by a test)
  and the four seeded Verus negative controls. Follow-up: `#1147`
  (production-linked second kernel) and extracting a byte-index scanner kernel
  if a proof is later required.
- Pre-change baseline benchmark requested by the incorporated coding plan
  (Task 2): measured, no longer outstanding. `benchmark_docstring_load` in
  `loader_bench.rs` (ignored, release profile, run with
  `cargo test --release -p rstest-bdd-macros --lib
  benchmark_docstring_load -- --ignored --nocapture`)
  times the production parse seam and annotation rewrite on pre-read 1-step
  and 60-step fixtures with no file I/O: on this host, median 8,528 us for 200
  small ordinary loads, 17,969 us for 200 small annotated loads, 52,361 us for
  40 large ordinary loads and 88,294 us for 40 large annotated loads. A
  temporary equivalent harness at baseline `1bf8d5eab` (detached worktree under
  `.cache`, own `CARGO_TARGET_DIR`, uncommitted) measured 13,543-15,444 us,
  14,229-16,766 us, 70,813-83,389 us and 72,976-87,168 us for the same
  fixtures: the baseline always paid two parses (normalizer plus loader), so
  ordinary loads are now cheaper and an annotated load costs about what the
  baseline always paid. The single-step load counts are pinned separately by
  `an_unchanged_source_is_parsed_once` and
  `an_annotated_source_is_parsed_twice_and_cached`.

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

- 2026-12-31: Closed the plan after M4. The header then read
  `Status: COMPLETE` (later reopened for the pre-merge review follow-up), the
  M4 docs/publication checkbox is ticked with the hosted CI evidence, the
  superseded proof figures in the M4 proofs entry point at the CodeScene
  remediation entry that replaced them, and `Outcomes & retrospective` records
  the delivered behaviour, proof and mutation evidence, and the hostile-host
  limitations. No remaining work: attributed bindings, handler signatures and
  caller-owned decoding stay with `#1017` and ADR-0032.

- 2026-12-31 (later): Recorded the verification boundary, the AST-source
  assumption and the two outstanding claims with their obstacle, compensating
  evidence and follow-up in `Outcomes & retrospective`; corrected the
  `Step::span` description in `docs/rstest-bdd-design.md` and
  `docs/developers-guide.md` (the span ends at the end of the step line, before
  its line ending) and removed a duplicated sentence from the developers'
  guide. No implementation change.

- 2026-12-31 (assessment follow-up): Reopened for the three CodeRabbit
  assessment findings. Corrected `Scenario::span` (it includes its last
  DocString) and the stale mid-directive `locate` note in
  `Surprises & discoveries`; superseded the M1 `dedent` export with D4; added
  D5 and D6 for the content contract and closing-fence rule; implemented typed
  `StripError` fallibility, the parser-faithful closing-fence scanner with
  `InvalidClosingFence`, and the raw `content` contract; added the
  closing-shape, parser-differential, independent UTF-16, cache-alias and
  snapshot-refresh tests and the expanded benchmark; corrected the kernel and
  proof scope documentation and added the negative witnesses; updated the
  patterns public-API recording with the three new items; recorded `#1138` and
  scanner-proof non-claims as outstanding claims.

- 2026-12-31 (scanner follow-up): Second CodeRabbit assessment reply
  `8258999708` left three scanner findings. Fixed same-line closing-fence
  followers accepted by `nl_eof()` (D7, tests in the patterns, macro loader and
  server, plus a property), guarded `match_nl`'s comment lookahead so nothing
  at or past the range end is read, and made the whitespace scan linear with a
  carried skip offset (D8, direct and 500,000-space timing tests). Added the
  parser-rejection test requested for trailing text after each closing shape.

- 2026-12-31 (scanner follow-up reply `8262677876`): Added an empty-range guard
  to `match_nl` (covering `start >= limit`, pinned by
  `an_empty_range_never_reads_the_byte_at_its_start`) and recorded the
  incorporated coding plan's pre-change baseline benchmark as an outstanding
  claim with its obstacle, compensating evidence and follow-up.

- 2026-12-31 (scanner follower scrub): Differential probes against the pinned
  parser found two further accepted followers: an `Examples:` keyword on the
  closing line and a tag list between the closing fence and `Examples:`, a
  following scenario or a rule. Bounded a scenario's last step at its first
  `Examples` keyword (`scenario_step_limit`, shared with the server, whose
  container limit would otherwise scan into the examples table) and accept a
  whitespace-separated tag list as a same-line follower (D9). Added parser-
  differential unit and property tests, updated the public-API recording with
  `scenario_step_limit`, and recorded the delta.

- 2027-01-01 (pre-merge follow-up): Addressed the 2026-12-31 CodeRabbit
  pre-merge findings. Added loader tests for every `StripError` arm and their
  diagnostics (`loader_errors.rs`), made the timing benchmark load through the
  production loader on fresh files (`loader_bench.rs`), documented malformed
  DocString outcomes in `docs/users-guide.md`, and added a compile-fail
  trybuild fixture (`docstring_invalid_closing_fence`) for the feature the
  pinned parser rejects before the DocString rewrite runs. No reachable feature
  file reaches `docstring_diagnostic` through `#[scenario]`: the pinned parser
  rejects trailing text after a first fence before the rewrite, and for a
  missing closer it absorbs following lines into the DocString body until it
  finds a fence or end of input, so the AST-derived range includes the
  absorbing fence and the locator still searches only that parsed range; the
  later-step non-recovery case is exercised against an explicit locator
  boundary in the patterns and server tests. The arm is covered by direct
  loader tests and the reachable closing-rule outcome by the trybuild case. A
  source the pinned parser accepts cannot produce overlapping located
  annotations, so the splice arm is reached through a synthetic AST (a cloned
  background step) rather than a feature file; the loader still surfaces any
  refusal as `StripError::SpliceFailed` with the step span and path.

- 2027-01-01 (rebase onto live main): Rebased the 22-commit series onto main
  `5c0270cb3` after PR `#1160` became conflicted. The only conflict was
  `crates/rstest-bdd/tests/trybuild_macros/normalized.rs`, where main added
  `run_path_only_diagnostics` and `target_path_normalizer` to
  `run_macro_diagnostics`; the resolution keeps main's path-only prelude and
  normalizer list and appends the new `docstring_invalid_closing_fence.rs`
  case. The developer guide's registration list of normalized fixtures gains
  the new fixture, and its reflowed list matches `mdtablefix`. The rest of the
  branch applies cleanly; no branch behaviour changed.

- 2027-01-01 (Windows CRLF staging fix): The first hosted run on head
  `460e26478` failed `build-test` only on the two Windows lanes, each at
  `runner::step_macros_compile`: `docstring_invalid_closing_fence.stderr`
  expects `Error at 7:9` but Windows reported `Error at 7:8`. A probe against
  the pinned `gherkin =0.16.0` showed its `peg` `position_repr` counts the `\r`
  of the failing line into the column, because a Windows checkout with
  `core.autocrlf` converts the committed LF `.feature` file to CRLF before
  trybuild staging copies the bytes verbatim (the repository has no
  `.gitattributes` forcing LF). The fix folds CRLF to LF when staging reads
  feature fixtures, in `staging/filesystem.rs::collect_feature_files` through
  `trybuild_macros/text_io.rs::read_normalized_fixture`, so the loader sees the
  committed LF bytes on every platform; trybuild's output and the normalizers
  already compare LF-normalized text. Added unit tests for the fold, a
  parser-differential test pinning `7:9` on LF and showing CRLF shifts it
  before normalization, a file-read test, and a staging-collection test proving
  nested `.feature` files fold CRLF while other files are skipped; documented
  the fifth staging rule in `docs/developers-guide.md`. No production DocString
  behaviour changed.

- 2027-01-01 (assessment follow-up): Addressed the two remaining findings from
  the assessment reply `8269485591` on head `460e26478`. Qualified the
  missing-closer guarantee in `docs/users-guide.md` and this plan: the bounds
  come from the pinned parser's AST, which may absorb a directive-looking line
  into the DocString body until it finds a fence, so the locator's guarantee is
  bounded by the parsed range rather than by author intent. Removed the
  anti-quadratic claim from `loader_bench.rs` and this plan: the benchmark
  compares annotated and ordinary loads at each size with loose bounds and does
  not assert cost growth between the two sizes.

- 2027-01-01 (formal review follow-up): Addressed the ten inline findings and
  eight additional comments from CodeRabbit review `6581546411` on head
  `e9f20f155`. Propagated errors from the `loader_bench.rs` helpers, returned
  the parser `Result` from the shared `ast.rs` test helper, and added custom
  diagnostic messages to the doctest assertions in `fence.rs`, `locate.rs` and
  `mod.rs`. Removed the `.expect()` calls from the server test helpers
  (`utf16_position`, `indexed_block`, `state_for`) and documented
  `index_feature`. Moved the loader tests onto `cap_std::fs_utf8::Dir`
  capabilities and `camino` paths through a shared `loader_fixture.rs`, keeping
  `std::os::unix::fs::symlink` with the explanatory comment. Qualified the
  missing-closer guarantee with the parsed AST range in the design section,
  plan summary and constraints, corrected the loader-normalizes-before-parsing
  sentence and included trailing closing-line comments in the server block
  span. Sorted splice removals by `(start, end)` with an order-independence
  regression test, and combined the long closing-fence diagnostic with
  `concat!`, passing the fence and `offset` positionally. Made the bridge
  checkers search a comment- and literal-blanked view from the new
  `scripts/kernel_bridge_source.py`, with literal-only refusal and
  doc-attribute acceptance tests; moved those cases into their own test modules
  so every script stays within the 400-line budget. No production DocString
  behaviour changed.

- 2027-01-01 (formal review repair): Addressed the remaining findings from the
  CodeRabbit follow-up on review `6581546411`. Gated the Unix-only
  `LoaderFixture::create_dir_all` and `remove_file` helpers on `unix` and
  expected `path` unused on non-Unix targets, fixing the Windows `-D warnings`
  build failure; moved attribute bracket matching into
  `kernel_bridge_source.attached_attributes`, which scans the literal-blanked
  structural view and extracts attribute text from the aligned active view,
  with bracket-in-doc-literal conditional-import regression tests for both
  bridge checkers; rewrote the N1-N3 `//!` docs to name each seeded fault, the
  production kernel it mirrors, its `main_nN.rs` / `make verus-negative`
  consumer, and the named diagnostic region where Verus reports the failure (the
  `ranges_disjoint` postcondition at `n1_kernel.rs:84`, the `spliced_len` loop
  invariant at `n2_kernel.rs:183`, and the `range_bounds` postcondition at
  `n3_kernel.rs:50`, matching the updated `VERUS_NEGATIVE_CONTROLS`); dropped
  the unfulfilled Windows `expect(dead_code)` on `LoaderFixture::path`, which
  `write` reaches on every target. The negative-control line shifts are
  arithmetic from removing three to six `//!` lines; hosted Proofs on
  `27673ce68` passed with these regions. No production DocString behaviour
  changed.

- 2027-01-01 (mutation survivors): Replaced the manual-only mutation evidence
  with in-place `cargo-mutants` 27.1.0 runs on a warm target (about 73 s per
  mutant on this host, which makes a full sweep feasible incrementally). The
  `fence.rs` sweep (5 mutants: 3 caught, 2 unviable) and the `mod.rs` +
  `locate.rs` sweep (56 mutants: 34 caught, 16 unviable, 6 missed) exposed four
  real test gaps: `LocatedDocString::deletion()` had no caller, empty ranges
  (`start == end`, inside the source and at its end) were not pinned, and a
  column-zero closing fence on the line after the opener sits exactly at
  `opening.line_end`. Added tests for each and reran the six missed mutants:
  five are now caught and one (`resume_line_start`'s `start + index + 1` turned
  into `start + index * 1`) is equivalent because the window then starts on a
  newline that `first_statement_line` skips as a blank line. Corrected the M4
  benchmark test name and qualified the historical `Status: COMPLETE` revision
  note. No production DocString behaviour changed.

- 2027-01-01 (more mutation survivors): The in-place sweep of `ast.rs`,
  `splice.rs` and `scan/newline.rs` (72 mutants: 36 caught, 20 unviable, 16
  missed) exposed three more gaps, all now covered: `step_search_in_sequence`
  was only reached through `step_searches`, so `tests/sequence.rs` pins every
  sequence index and the `None` results at and past the step count; each clause
  of `splice_removals`' range check was redundant for the existing fixtures, so
  one table gives every clause its own rejecting input; and `match_nl` had
  untested CR/LF shapes (comment CRLF with a tail, a bare CR in a comment, a CR
  at the source end, a truncated CR, a whitespace run ending at the limit). The
  rerun of the missed mutants caught all the real survivors. Four remain
  equivalent: `cr_line_ending` returning `None` (the comment scan advances past
  the CR and finds the same LF, or the same range end, reporting `Matched` at
  the source end and `Truncated` otherwise, so the `nl()` result is unchanged),
  and the three `splice_removals` `||` → `&&` mutants at lines 33-35, which a
  later `ranges_disjoint` call or `source.get(...)?` still rejects as out of
  bounds or off a character boundary. No production DocString behaviour changed.

- 2027-01-01 (baseline benchmark): Added the ignored release
  `benchmark_docstring_load` to `loader_bench.rs` (no file I/O: the production
  parse seam plus `rewrite_source_if_needed`) and ran it against an equivalent
  temporary harness at baseline `1bf8d5eab` in a detached worktree. Recorded
  the measured medians in `Outcomes & retrospective`, resolving the coding
  plan's pre-change baseline outstanding claim. Extracted `ColdFixture`,
  `cold_fixtures` and `median_cold_micros` so `benchmark_docstring_load` no
  longer nests loops (the CodeScene "Bumpy Road Ahead" finding on the previous
  head); the report lines are unchanged. No production DocString behaviour
  changed.

- 2027-01-01 (kernel and scan sweeps): Completed the in-place sweeps of
  `kernel.rs` (38 mutants: 35 caught, 1 missed equivalent `range_bounds` `>` →
  `>=`, 2 non-terminating `+=` → `*=` timeouts) and `scan.rs` (104 mutants: 76
  caught, 13 unviable, 7 missed, 8 non-terminating timeouts). Six real scan
  survivors are now pinned by tests in `docstring/tests/scan.rs`
  (`range_within`'s start and end clauses, `next_body_position`'s range-end
  guard and resume jump, `tag_follower_len`'s leading-whitespace and tag-char
  clauses) and caught on rerun; the seventh (`newline_ending` `index > 0` →
  `index >= 0`) is equivalent because `index` is the `\n` offset. The scan
  timeouts are loop-guard and step-arithmetic mutations (`lines` and
  `next_body_position`) that hang the suite instead of failing. Replaced the
  "full sweep outstanding" claim in `Outcomes & retrospective` with the
  completed totals and removed the manual-only mutation rationale. No
  production DocString behaviour changed.

- 2027-01-01 (status close-out): Recorded that the outstanding claims are
  accepted under the issue's outstanding-claim clause and the approved coding
  plan's deferral of `#1138` and `#1147`, set the status to `COMPLETE`, and
  corrected the `#1138` evidence note to name its draft PR `#1173`. No
  production DocString behaviour changed.
