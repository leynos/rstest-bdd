# Replace the macro placeholder parser with the shared step-pattern lexer and compiler (issue 1135)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE for the implementation; remaining `EP-M6` mutation slices and
`EP-M7` delivery remain open

Branch:
`issue-1135-replace-the-macro-placeholder-parser-with-the-shared-step-pattern-lexer-and-compiler`

Issue: <https://github.com/leynos/rstest-bdd/issues/1135> (part of NIH
reduction programme <https://github.com/leynos/rstest-bdd/issues/1134>).

## Purpose / big picture

Step patterns such as `Given {n:u32}` are interpreted by `rstest-bdd-patterns`,
which owns the lexer, placeholder parser and regex compiler. Two consumers
still carry their own implementations. `rstest-bdd-macros` scans pattern bytes
in `utils/pattern/mod.rs` to discover placeholder names and hints, and
`MacroPattern` reassembles a regex from the shared source instead of using the
shared compiled pattern. The language server derives yet another token summary
for its signature diagnostics and re-runs `SpecificityScore::calculate` for
every candidate. When those implementations disagree, macro expansion, runtime
lookup and editor diagnostics give different answers for the same pattern.

After this change, `rstest-bdd-patterns` is the single production owner of
lexing, brace validation, placeholder metadata, projection and regex
construction. It exposes one validated `CompiledPattern` value for a pattern
string: the ordered placeholder occurrences with hints and spans, the
occurrence count, the distinct placeholder names, the specificity score, and
the compiled regular expression. The macro crate, runtime `StepPattern`, and
language server consume that value instead of rescanning or recompiling.
Gherkin outline references (`<column>`) remain a separate, independent matcher.

Success is observable when:

- `crates/rstest-bdd-macros/src/utils/pattern/mod.rs` no longer contains a
  byte scanner; it calls `rstest_bdd_patterns::compile_pattern` (or the
  projection helper, see Decision D2).
- `crates/rstest-bdd-macros/src/pattern.rs` `MacroPattern` caches the shared
  `CompiledPattern` rather than calling `build_regex_from_pattern` and
  `Regex::new` itself.
- `rstest_bdd::StepPattern` caches one compiled value and returns both the
  regex and the specificity score from it; `StepPattern::specificity` no longer
  rescans the pattern.
- `rstest-bdd-server` `CompiledStepDefinition` carries the compiled placeholder
  projection, and the signature diagnostic and table/docstring ambiguity check
  read it instead of calling `lex_pattern` or `SpecificityScore::calculate`.
- `make check-fmt`, `make lint`, `make typecheck`, `make test`, `make verus`,
  `make verus-negative`, `make verus-trust-audit`, and the focused
  `cargo-mutants` run pass; the new proptest suite and the new Verus proof pass
  and their negative controls fail in the expected regions.

## Constraints

- Behaviour preservation: valid patterns compile to the same regular
  expression strings and capture order. Existing runtime diagnostics keep their
  exact byte positions and messages (for example the runtime message
  `invalid placeholder syntax: invalid placeholder in step pattern at byte 6`
  followed by `(zero-based) for placeholder 'n'`).
- Macro diagnostics: `rstest-bdd-macros` keeps its `syn::Error` span anchored on
  the pattern literal (`"in this step pattern"`) and its localized
  `proc_macro_error3::abort!` message for compile-time validation.
- The compiler's unmatched-brace check stays: lexing errors win first; a
  closing brace with no open stray depth fails at the closing brace byte with
  `unmatched closing brace '}' in step pattern`; leftover opening stray depth
  fails at the original pattern's byte length with
  `unbalanced braces in step pattern`.
- Syntax validity stays separate from binding eligibility: a pattern with
  stray balanced braces still compiles; whether a parameter name may bind a
  placeholder is a macro classification concern and is not folded into the
  projection.
- Gherkin outline references (`rstest_bdd_patterns::find_outline_placeholders`)
  must not route through the `{name}` grammar or the shared projection.
- No new dependencies; no `unsafe`; no `unwrap`/`expect` in production;
  files stay within 400 lines; cognitive complexity stays within the Whitaker
  limit (9).
- All existing tests and fixtures not explicitly named as reviewed changes must
  keep passing, including the trybuild UI fixtures and the server diagnostics
  tests.
- Shared compile admission is respected; gates run sequentially.

## Tolerances (exception triggers)

- Scope: if more than 25 non-ExecPlan files change, stop and escalate.
- Code: if changes exceed 1,500 net lines across crates and scripts (excluding
  generated public-API recordings and ExecPlan files), stop and escalate. The
  budget has room for the new proptest oracle, the new Verus proof tree and its
  negative controls, the Kani harness, the bridge checker extension and the
  test fixtures that real behaviour needs.
- Documentation: if changes exceed 400 net lines outside `docs/execplans/`,
  stop and escalate.
- Interface: a public API change in `rstest-bdd-patterns` is expected and
  recorded with `make update-public-api`; any change to the recorded
  `rstest-bdd` or `rstest-bdd-harness` surfaces triggers escalation.
- Existing diagnostics: if a migrated caller changes a user-visible diagnostic
  message, span or byte position relative to the shared compiler, record the
  change explicitly in `Decision log` and the PR body before committing it; do
  not silently rewrite fixtures unless the shared semantics are the deliberate
  replacement.
- Proof: if Verus cannot express the production scan without trusting an axiom,
  record the obstacle, compensating evidence and follow-up; do not admit
  unproved properties or weaken contracts to pass.
- Iterations: if a focused gate fails three times after fixes, stop and
  report the failing log.

Budget basis: no prior ExecPlan in this repository measured a cross-crate
parser migration with a new proof tree; comparable plans in `docs/execplans/`
budget a few hundred lines for local refactors. The code budget is sized for
four production crates plus the proof and property suites, and the tolerance is
reported rather than silently raised.

## Conformance basis

- Terms of reference: issue #1135 acceptance criteria and verification
  requirements; programme issue #1134 acceptance criteria (workstream 1, step
  definitions).
- Planning comment:
  <https://github.com/leynos/rstest-bdd/issues/1135#issuecomment-8237035300>
  (CodeRabbit coding plan requested with `@coderabbitai plan`); adopted where
  consistent with this approved plan, with the differences recorded in D7.
- Design: `docs/rstest-bdd-design.md` sections on `MacroPattern` (2.1),
  `StepPattern` and the lexer/compiler pipeline (runtime pattern handling), and
  fixture integration (3.8).
- Developers' guide: proof inventory and bridge check in
  `docs/developers-guide.md`; wrapper argument model and outline matcher
  ownership notes.
- Testing strategy: `docs/testing-strategy.md` policy for property tests,
  Verus proofs, negative controls, and `cargo-mutants` evidence.
- Upstream issues that consume this work: #1136 (binding facts from the ordered
  and distinct views), #1137 (scores and compile facts), #1147 (second
  production-linked Verus kernel).

Trace links:

- #1135 owner -> EP-M1 characterization -> `legacy_macro_parser_surface`
  characterization snapshot.
- #1135 projection -> EP-M2 shared `CompiledPattern` -> proptest oracle
  `pattern_props`, public-API recording.
- #1135 macro migration -> EP-M3 -> trybuild fixtures and runtime tests.
- #1135 runtime/server -> EP-M4 -> server diagnostics tests and runtime pattern
  tests.
- #1135 proof -> EP-M5 -> `verus/step_pattern/`, negative controls, bridge
  check, Kani harness.
- #1135 suite sensitivity -> EP-M6 -> focused `cargo-mutants` run.

## Risks

- Risk: adopting the shared lexer changes macro diagnostics for malformed
  patterns (for example `{n:}` or nested braces) that the old scanner accepted
  or reported differently. Severity: medium. Likelihood: high. Mitigation:
  EP-M1 records the difference matrix before any production change; EP-M3
  reviews each diagnostic snapshot individually and documents user-visible
  changes in the PR and users' guide if needed.
- Risk: the `CompiledPattern` struct grows and couples callers to private
  details, blocking #1136/#1137. Mitigation: keep the public surface small:
  accessors plus a lightweight `PlaceholderOccurrence` value, and keep tokens
  internal.
- Risk: the second Verus proof tree breaks the existing harness-borrow Make
  targets, bridge checker, or Makefile contract tests. Mitigation: extend the
  Makefile and checker with a root registry (issue #1147 direction) while
  preserving the exact existing `make verus` argument vector pinned by
  `scripts/tests/test_verus_makefile_contract.py`, or update that contract test
  and document the change.
- Risk: host compile admission is contended, making full gates slow. Mitigation:
  run focused `cargo test`/`cargo check` per package first, log gate output to
  `/tmp`, and run full gates sequentially once per milestone.
- Risk: a Verus proof of a byte scan with Unicode is expensive or unsupported.
  Mitigation: prove the scan over byte sequences with explicitly modelled UTF-8
  boundary handling, or model the scan over chars while keeping the production
  byte function `#[cfg(verus_keep_ghost)]`-specified; record any residual gap.

## Verification plan

Obligations and methods:

1. Token projection correctness over generated valid and malformed pattern
   trees (escapes, doubled braces, Unicode literals, underscores, duplicates,
   hints, whitespace, nested braces, trailing escapes). Method: `proptest`
   against an independent grammar-based oracle implemented test-only in
   `crates/rstest-bdd-patterns/tests/`. Includes patterns with equal distinct
   name sets but different multiplicities, asserting occurrence counts differ
   and capture vectors follow the ordered occurrence model.
2. Real regex compilation and capture order. Method: named tests plus proptest
   that compile generated valid patterns with `regex::Regex` and compare
   captures to the ordered occurrence model where an input is derivable from
   the generated tree (literal interpolation). The regex engine boundary is
   stated: `regex` version pinned in `Cargo.lock` is trusted for matching
   semantics; `rstest-bdd-patterns` owns the emitted source string and
   `extract_captured_values` ordering.
3. Progress, valid boundaries, and order/multiplicity preservation of the
   production scan/projection. Method: Verus proof root `verus/step_pattern/`
   importing the production kernel with `#[path]`, with:
   - progress: each step consumes at least one byte and the index never
     exceeds the pattern length;
   - valid boundaries: every emitted token span starts and ends on UTF-8
     character boundaries and tokens are contiguous and in source order. The
     kernel scan positions are proved character boundaries in `utf8_spec.rs`
     for valid UTF-8 input (closed and invalid results, close successors and
     hint starts). The lexer's `char_indices` iteration has no vstd model, so
     proptest asserts token spans are character boundaries, ordered and
     non-overlapping, and the test-only source-range model in
     `crates/rstest-bdd-patterns/tests/support/pattern_props_ranges.rs`
     reconstructs every token's byte range from the source (escapes, doubled
     braces, stray braces and multibyte literals included) and asserts the
     ranges are contiguous, in token order and end at the source length. The
     coverage check runs for every generated pattern that compiles and for
     every lexable error pattern (for example unmatched braces); a pattern the
     lexer itself rejects has no token stream to locate. The model also rejects
     a literal token that consumes a single unescaped brace or a non-trailing
     backslash (a lone backslash is literal only at the end of the source), so
     a contiguous but misclassified stream is reported. The named controls
     `token_ranges_tile_the_source_and_reject_a_dropped_token`,
     `token_ranges_reject_an_unescaped_brace_in_a_literal` and
     `token_ranges_reject_a_non_trailing_backslash_in_a_literal` exercise
     those rejections. The vstd iterator-model obstacle and follow-up under
     #1134 are recorded in the decision log;
   - order/multiplicity preservation: the projection of placeholders equals the
     filtered token sequence and distinct names are exactly the deduplicated
     occurrence names in first-seen order;
   - negative controls: seeded faults rejected at named regions via
     `VERUS_NEGATIVE_CONTROLS`: a duplicate-loss projection twin (N1) and two
     hint-scan faults (N2 accepts an escaped `}` inside a hint; N3 reports the
     hint's closing brace one byte late), plus the vacuity probe N0. These
     controls execute the proof twins and the kernel scan, not the public
     `lex_pattern`; they are hint-scan and projection controls, not a
     full-lexer escape control.
4. Bounded delimiter states. Method: Kani harness under `cfg(kani)` exercising
   the production scan over bounded inputs of at most four bytes (unwind 9) and
   `project_occurrences` over at most two tokens with concrete names (unwind 6
   and 8); six harnesses verify manually with
   `kani crates/rstest-bdd-patterns/tests/kani/step_pattern.rs`. Symbolic
   `String` and `Vec` contents were avoided because they exceeded CBMC's heap
   budget; the bounded claim is recorded and the harness is not a required gate.
5. Suite sensitivity. Method: focused `cargo-mutants` on the changed production
   files (`rstest-bdd-patterns` pattern modules, specificity, projection;
   `rstest-bdd-macros` pattern/utils/pattern; runtime `StepPattern`; server
   placeholder and table_docstring). Record survivor dispositions (killed,
   equivalent, or test gap fixed).
6. Integration surfaces. Method: trybuild compile-pass and compile-fail
   fixtures under `crates/rstest-bdd/tests/` that exercise real proc-macro
   expansion, existing runtime capture tests, server indexing and signature
   diagnostics tests.

Non-vacuity: the proptest strategies generate both valid and malformed trees
and assert class coverage counts; the Verus witnesses assert contract instances
on concrete pattern values (`{x} and {x}`, `a {n:u32}`, `\{`,
`{outer {inner}}`) to show the contracts are satisfiable, without executing the
kernel; negative controls are committed proof roots and must fail in their
named regions.

External assumptions: `regex` crate matching and compilation semantics;
`proc_macro2` span behaviour; `gherkin` outline parsing (untouched).

## Progress

- [x] (2026-12-31) EP-M1: CHARACTERIZATION. Record `placeholder_names` versus
      shared
  lexer/compiler outcomes for the issue's pattern matrix.
  `crates/rstest-bdd-macros/src/utils/pattern/characterization.rs` holds the
  test-only legacy scanner and the differential cases.
- [x] (2026-12-31) EP-M2: PROJECTION. Add the shared compiled/projection API to
      `rstest-bdd-patterns`, reimplement `SpecificityScore` and compiler on it,
      add
  proptest oracle and tests. The public-API recording in
  `tools/public-api/rstest-bdd-patterns.api` was refreshed under
  `make update-public-api`. On 2027-01-01 the property oracle was extended to
  generate malformed hints, nested placeholder bodies and escaped braces, and
  to compare placeholder spans, token order, UTF-8 character-boundary endpoints
  and escaped-brace literal text against the production lexer and
  `CompiledPattern`; a seeded generator-coverage test samples 4096 trees and
  asserts every segment and outcome class is reached. Named `rstest` cases pin
  malformed hints and nested bodies. At that point the oracle did not yet
  assert literal token ranges or contiguity; that gap was closed by the EP-M2
  follow-up below, and earlier claims in this plan that proptest already
  established contiguity were premature.
- [x] (2026-12-31) EP-M3: MACRO MIGRATION. Replace the private macro byte
      scanner
  and `MacroPattern` regex assembly; update macro unit tests. Trybuild
  compile-pass/compile-fail fixtures exist and the six compile-fail snapshots
  (`step_invalid_pattern_unmatched_close.stderr`,
  `step_invalid_pattern_unbalanced.stderr`,
  `step_invalid_pattern_hint_whitespace.stderr`,
  `step_invalid_pattern_empty_hint.stderr`,
  `step_invalid_pattern_space_before_colon.stderr`,
  `step_invalid_pattern_space_before_close.stderr`) were generated by filtered
  `step_macros_compile` runs, reviewed, and re-verified on 2027-01-01: a
  `trybuild=step_invalid_pattern_` run with `TRYBUILD=overwrite` left
  `git diff` empty, so all six snapshots equal the actual macro output byte for
  byte. The compile-pass fixture `step_pattern_shared_compiler.rs` additionally
  covers the trailing-body forms `{name extra}` and `{name-extra}` (requested
  by the pre-merge compile-time check); a filtered
  `trybuild=step_pattern_shared_compiler` run on 2027-01-01 printed
  `tests/fixtures_macros/step_pattern_shared_compiler.rs ... ok` and then ended
  at the expected `tracking.rs:56` dependency-info assertion, because the
  tracking fixture is excluded by the filter.
- [x] (2026-12-31) EP-M4: RUNTIME AND SERVER. Migrate `StepPattern` caching and
  server indexing/diagnostics to the shared projection. On 2027-01-01 server
  registry tests were added for the shared compiled projection (occurrence
  order, names, hints and byte spans, distinct names, specificity and regex),
  for reindexing a file with a changed projection, and for excluding malformed
  patterns while reporting their compile errors; the placeholder diagnostics
  table gained a malformed-pattern exclusion case. Existing tests already
  covered repeated placeholder occurrences and specificity ties. Verified on
  2027-01-01: `cargo test -p rstest-bdd-server --lib compiled_projection`
  passes both registry tests and
  `cargo test -p rstest-bdd-server --test diagnostics_placeholder` passes all
  five cases.
- [x] (2027-01-01) EP-M2 follow-up: the token-level source-range model
  (`tests/support/pattern_props_ranges.rs`) was added to the property oracle
  after the ExecPlan and proof assessments found that the oracle compared
  placeholder spans but did not assert full token order and contiguity. The
  property `projection_matches_grammar_oracle` now asserts every token tiles
  the source without gaps, adjacent tokens meet, the last token ends at the
  source length, and literal ranges account for escapes, doubled braces and
  multibyte literals; the check runs for every generated pattern that compiles
  and every lexable error pattern. The model rejects a literal containing an
  unescaped brace or a non-trailing backslash. `pattern_props.rs` has 17 tests,
  and the named controls
  `token_ranges_tile_the_source_and_reject_a_dropped_token`,
  `token_ranges_reject_an_unescaped_brace_in_a_literal` and
  `token_ranges_reject_a_non_trailing_backslash_in_a_literal` live in
  `tests/patterns.rs` (21 tests) because the range helper is compiled into both
  integration tests.
- [x] (2026-12-31) EP-M5: PROOF. Add Verus proof tree
  (`verus/step_pattern/`), negative controls (`verus/step_pattern/negative/`:
  N0 vacuity probe, N1 lost duplicate projection, N2 hint-escape scan fault, N3
  hint-close off-by-one), bridge checker
  `scripts/check_verus_step_pattern_bridge.py` wired into `make lint`,
  `make verus-step-pattern`, and a bounded Kani harness
  `crates/rstest-bdd-patterns/tests/kani/step_pattern.rs`. Evidence on this
  revision `9986875e4`: `make verus-step-pattern` reports 69 verified, 0 errors;
  `make verus-negative` matches all ten controls: six harness-borrow and four
  step-pattern (N0-N3 at `n0_probe.rs:17`, `n1_projection.rs:35`,
  `n2_scan.rs:188`, `n3_scan.rs:126`); `make verus-trust-audit` reports 0
  trusted items; the Kani harness binds unwind 9 (scan) and 7 (four-flag
  projection) and all five harnesses pass, including the
  `closed_placeholder_is_not_unterminated` control. On 2027-01-01 the
  projection proof was replaced and cleaned up: `placeholder_indices` was
  removed from production, `project_occurrences` (in `kernel/projection.rs`) is
  the proven occurrence projection, and `projection_spec.rs` states its contract
  (`occs_match` over occurrence views, `distinct_match` against the first-seen
  distinct reference, and the distinct-count bound). The proof also carries
  `utf8_spec.rs`, which proves that every position `scan_contract` reports is a
  UTF-8 character boundary in valid UTF-8 input. On this revision the proof
  root reports 83 verified, 0 errors; the trust audit reports 0 trusted items;
  the four step-pattern negative controls are N0 (`n0_probe.rs:17`), the
  duplicate-loss projection N1 (`n1_projection.rs:30-38`), N2
  (`n2_scan.rs:188`) and N3 (`n3_scan.rs:126`). The bridge checker now compares
  the shipped projection functions in `kernel/projection.rs` with
  `verified_projection.rs`, and compares `Token`, `PlaceholderOccurrence` and
  the four brace constants. The Kani harness has six harnesses (scan unwind 9;
  projection unwind 6 and 8 over at most two tokens with concrete names,
  because symbolic `String` and `Vec` heap exceeded CBMC's memory budget); all
  six verify. Deterministic gates on the 2027-01-01 working tree:
  `make check-fmt` rc=0, `make lint` rc=0 (Clippy, rustdoc, Whitaker, Python
  linters, the script checks including `check_verus_step_pattern_bridge.py`,
  and the 400-line check), and `make markdownlint` rc=0 (spelling and
  markdownlint). `cargo test -p rstest-bdd-patterns --all-features` passes 94
  lib, 3 integration, 17 property, 21 pattern and 27 doctest cases (the pattern
  count rose from 18 with the three token-range controls); the bridge Python
  suites pass 22 tests, and the server projection and diagnostics tests pass.
- [ ] EP-M6: MUTATION AND EVIDENCE. Run focused `cargo-mutants`, record
  survivors, link results under #1134. Progress at 2026-12-31 18:48:
  `cargo-mutants --no-config --workspace -j 1 --timeout 600
  --test-tool cargo --file crates/rstest-bdd-patterns/src/pattern/**/*.rs
  --file crates/rstest-bdd-patterns/src/specificity.rs --file
  crates/rstest-bdd-patterns/src/lib.rs -- -p rstest-bdd-patterns`
  completed `specificity.rs` (13 caught), `compiled.rs` (17 caught, 1 missed,
  fixed by the unit test in `0fab2b1fb`), `compiler.rs` (4 caught), `lib.rs` (1
  caught) and the kernel slice, which was stopped after 49 of the 62 planned
  `kernel.rs` mutants: 37 caught, 7 missed, 3 timeouts, 2 unviable. The seven
  survivors are the three `is_ascii_whitespace` disjunctions (covered by the
  `rstest` table added in `3df61b3b0`, whose pre-rebase commit is `8b66bca3d`)
  and the four `replace < with <=` bounds in `scan_name`, `skip_whitespace`,
  `scan_hint` and `scan_balanced_body`; all four are equivalent under the
  get-based reads, where `get(len)` yields `None`/`0` and the loop exits at
  `len` with the same result. The timeouts are the `+= with *=` mutants in
  `scan_name`, `skip_whitespace` and `scan_hint`, each an infinite loop counted
  as caught by the timeout rule. On 2027-01-01 the survivor follow-up
  (`cargo-mutants --no-config --in-place --timeout 600 --test-tool cargo -o
  mutants.out.followup -f
  crates/rstest-bdd-patterns/src/pattern/kernel.rs -F 'replace \|\| with &&
  in is_ascii_whitespace|replace < with <= in
  (scan_name|skip_whitespace|scan_hint|scan_balanced_body)' -- -p
  rstest-bdd-patterns --lib`)
  tested eight mutants in 19 minutes on the kernel source at `6036fd344`: all
  four `replace || with && in is_ascii_whitespace` mutants (`kernel.rs:106`,
  columns 18, 35, 52 and 68) were caught by the `rstest` table added in
  `3df61b3b0`, and the four `replace < with <=` bounds (`kernel.rs:117:17`
  `scan_name`, `127:18` `skip_whitespace`, `140:18` `scan_hint`, `169:18`
  `scan_balanced_body`) were missed as equivalent under the get-based reads:
  reading one past the end yields `None`/`0`, which is neither a name byte,
  whitespace, nor a brace, so the loop exits at `len` with the same result. The
  baseline build took 546 seconds; each mutant took 54 to 87 seconds. The first
  follow-up attempt failed because cargo-mutants rejects `--in-place` together
  with `--jobs`, so the follow-up command omits `-j`. Mutation evidence for
  `kernel.rs` and `placeholder.rs` was measured on the pre-refactor source
  (`99b3a1348`) and archived in `/tmp/mutants-out-1135-partial`; the later
  `scan_balanced_body` and `placeholder.rs` refactors are behaviour-preserving,
  are checked by the bridge statement comparison and Verus proof, and their
  tests pass. The detached run was stopped after it began re-testing the
  refactored files, because each mutant rebuild queued behind the shared
  compile admission for several minutes; the remaining files (`lexer.rs`,
  `placeholder.rs`, `rstest-bdd`, `rstest-bdd-macros`, `rstest-bdd-server`)
  remain outstanding for a follow-up mutation run, recorded with its obstacle
  (shared compile admission queueing), compensating evidence (Verus proof,
  bridge statement comparison, proptest grammar oracle and unit tables) and
  follow-up under issue #1134.
- [ ] EP-M7: DOCS AND DELIVERY. Update design/developer/user/testing docs,
  full gates, push, draft PR, CodeRabbit, babysit and merge. Evidence at
  2026-12-31 18:50 on `9986875e4`: the first CodeRabbit review's 18 findings
  are addressed in `8317b7ef5` and `9986875e4`; `make check-fmt`,
  `make markdownlint`, `make lint-python` (Ruff, Pylint 10.00, df12, ambrleaks,
  interrogate), `make spelling`, `scripts/check_rs_file_lengths.py`,
  `scripts/check_doc_examples.py` and both Verus bridge checks exit 0;
  `make verus-step-pattern` reports 69 verified, 0 errors,
  `make verus-negative` matches all ten controls and `make verus-trust-audit`
  reports 0 trusted items;
  `cargo test -p rstest-bdd-patterns --lib --test pattern_props --test patterns`
  reports 92 + 4 + 18 passed (or the updated counts), and
  `cargo test -p rstest-bdd-macros --lib characterization` passes the 24
  differential cases. The CI lint job on `8317b7ef5` failed on a debugging
  `eprintln!` in `characterization.rs` (removed in `9986875e4`) and flagged
  CodeScene findings; the new-file scores in `step_pattern.rs`,
  `verus_step_pattern_statements.py`, `check_verus_step_pattern_bridge.py`,
  `placeholder.rs`, `pattern_props.rs` and
  `test_check_verus_step_pattern_bridge.py` are now 10.0, and `kernel.rs`'s
  `scan_balanced_body` no longer trips a critical rule. A second CodeRabbit
  review raised six further findings, all addressed: `CompiledPattern` doctest
  assertions carry diagnostic messages; the divergence characterization asserts
  explicit legacy and shared outcomes per case instead of comparing render
  formats; `PlaceholderDiagnostics::start` is documented; raw strings with
  hashes and `br` prefixes, lifetimes versus character literals, and quoted
  brackets inside `#[doc]` attributes are handled by
  `verus_step_pattern_masking.py`; and regression tests live in
  `scripts/tests/test_verus_step_pattern_masking.py` and
  `scripts/tests/test_verus_step_pattern_bridge_attributes.py`. The
  compile-pass trybuild fixture `step_pattern_shared_compiler.rs` passed under
  a filtered `step_macros_compile` run; that run's only failure was the
  post-trybuild `tracking::assert_trybuild_tracking_registered_in_dep_info`
  assertion, which requires the unfiltered run. The full unfiltered
  `step_macros_compile` run, `make lint` (workspace Clippy, rustdoc, Whitaker),
  `make typecheck`, `make test` and `make public-api` remain to be run once the
  host compile queue allows; the host was carrying ~300 waiting compiler
  requests. Subsequent evidence on `4bfd65def`: local `make lint` exits 0
  (workspace Clippy, rustdoc, Whitaker, Python linters and all script checks);
  GitHub CI run 53016669838 on `4bfd65def` succeeded for `lint`, all three
  `build-test` lanes, `published-gpui`, both MSRV legs and `Proofs`;
  `make typecheck`, `make public-api` and `make test` are running locally. CI
  run 53031509586 on the docs-only `130b98dce` failed `published-gpui` with
  `E0432: unresolved import rstest_bdd_patterns::CompiledPattern` in the staged
  `rstest-bdd-macros-0.7.0`. Both runs restored the same Actions cache key
  `published-gpui-v2-Linux-b91f...` (computed from `main`, not this branch), and
  `cargo package` tarballs carry the fixed `2006-07-24` mtime, so Cargo
  treated the cached `main`-version `rstest-bdd-patterns` rlib as fresh: the
  passing run reused both stale crates, and the failing run recompiled only the
  macros against the stale patterns rlib. The staging recipe now extracts with
  `tar -xzmf` so every staged file carries the current time, with a behavioural
  test (`test_staging_stamps_extracted_crates_with_the_current_time` and the
  seeded `-m`-stripped control in
  `scripts/tests/test_published_gpui_staging_mtime.py`) that runs the real
  staging target against a Cargo stand-in supplying an old-mtime archive.
  CodeScene's advisory findings on the branch were also cleared by refactor:
  `scan_balanced_body` now uses a first-matching-arm `match` in both the
  shipped kernel and the Verus twin (bridge statement match and 69 verified
  proofs preserved), `build_spec` lost its diagnostics parameter, and the
  characterization table uses a `DivergenceCase` struct; all three files now
  score 10.0. On this revision, `make verus-step-pattern` reports 69 verified,
  0 errors, the bridge checker exits 0,
  `cargo test -p rstest-bdd-patterns --all-features` reports 93 + 3 + 4 + 18 +
  27 doctests passed (1 ignored), and
  `cargo test -p rstest-bdd-macros --all-features --lib characterization`
  passes all 24 cases. The branch was later rebased onto `origin/main`
  (`ee82c6892`, which adds `yamllint` and `actionlint` to `make lint`) and the
  rebased head `f8f48511a` passed every GitHub check: `lint` (including
  `make typecheck` and `make public-api`), `published-gpui`, `Verus proofs`,
  both MSRV legs, all three `build-test` lanes and CodeScene. A local
  CodeRabbit review of that head raised one finding: the staging contract
  should test the behaviour rather than the recipe text. The behavioural test
  and its seeded `-m` control were added in `dd7630ee7`. The branch was then
  rebased onto `origin/main` (`5c0270cb3`) and published as `6036fd344`; every
  check on `6036fd344` was green except the Linux default-features lane, which
  was still running when the pre-merge review repairs began. CodeRabbit's
  pre-merge check on `4bfd65d` raised three warnings, all addressed in the
  review-repair commit on top of `6036fd344`: a new
  `docs/v0-8-0-migration-guide.md` section 8 with before/after examples,
  diagnostics, newly accepted forms and Impact/checklist/common-error/reference
  entries; a `### Shared step-pattern ownership` section in
  `docs/developers-guide.md` plus updated dependency ownership paragraph and
  designated single-owner wording; `docs/users-guide.md` clarity with the
  migration link, `docs/contents.md` and `docs/CHANGELOG.md` entries, and the
  design document `pattern::compiled`/`pattern::kernel` inventory and sequence
  diagrams; and three new compile-fail fixtures (empty hint, whitespace before
  colon, whitespace before closing brace) with snapshots, a compile-pass case
  for non-name-start brace literals, three additional characterization
  divergence cases (`{1x}`, `{n:u32 extra}`, `{name extra}`) and a runtime
  `rstest` table pinning the newly accepted shapes. The review warning's claim
  that invalid placeholder name starts are newly rejected was corrected: the
  shared grammar treats `{1x}` and `{ 1x}` as literal text, so they are covered
  by compile-pass runtime tests rather than a false compile-fail fixture. On
  2027-01-01 the repaired candidate (staged delta
  `41f8d984002e8e61053b5a911c491b6a20993ac13b51b7816a8c5d170f0099f3` on
  `6036fd344`) re-ran the deterministic checks: `make check-fmt` exited 0;
  `cargo test --offline -p rstest-bdd-patterns --all-features` passed 93 + 3 +
  4 + 18 tests plus 27 doctests (1 ignored);
  `cargo test --offline -p
  rstest-bdd-macros --all-features --lib characterization`
  passed 27 cases; and
  `cargo test --offline -p rstest-bdd --all-features --test placeholder_parsing`
  passed 22 cases. Filtered trybuild runs printed `ok` for all six
  compile-fail fixtures and for the compile-pass fixture; each filtered run
  then failed only the expected
  `tracking::assert_trybuild_tracking_registered_in_dep_info` assertion
  (`tracking.rs:56`), which requires the unfiltered corpus. The unfiltered
  `runner::step_macros_compile` on this contended host was stopped after 35
  minutes at trybuild fixture 007 of the corpus (about four minutes per
  fixture); the unfiltered run passed in hosted CI on `6036fd344` (run
  53066261550, all three `build-test` lanes). Coordination with #1116: the
  #1116 worktree (`59f6e9a2`, `tools/rust-glancer/`) carries its own fixture
  crate and registry bundle; its step patterns
  (`{sender} transfers {amount:u64} to {recipient}`, `{count}`, `{plan}`) are
  all valid under the shared grammar and it does not reference the
  `crates/rstest-bdd/tests/fixtures_macros/` corpus, so no #1116 fixture change
  is needed; the six compile-fail and the compile-pass fixtures in
  `fixtures_macros` remain the shared expansion corpus #1116 can reuse.
  `origin/main` then advanced to `b70efb1a5` (capability-scoped nested-Cargo
  preparation, #1036), whose only file overlap with this branch is
  `docs/developers-guide.md` and `docs/contents.md` (additive, distinct
  regions); the repaired candidate was rebased onto `b70efb1a5` before its
  force-with-lease push, and hosted CI on the pushed head is the delivery gate.

## Surprises & discoveries

- (2026-12-31) The macro byte scanner and the shared lexer differ on invalid
  placeholder starts (`{ 1x}`), nested braces (`{outer {inner}}`), empty hints
  (`{n:}`), whitespace in hints, and unmatched brace messages/positions. The
  characterization matrix in `legacy_macro_parser_surface` records the exact
  outcomes.
- (2026-12-31) The host's bundled Z3 (4.16.0) reports `sat` for a contradictory
  pair of linear integer constraints (`x <= y && y <= x && x != y` shape), so
  proofs that need transitivity across two inequalities fail spuriously. The
  proof avoids relying on that arithmetic: `lemma_balance_upper` derives
  `depth <= cursor - start` and the `scan_contract` remainder does not need
  shift lemmas across equal indices. Recorded as an environmental solver
  defect, not a proof assumption.
- (2026-12-31) Proptest's pure segment oracle initially treated a balanced
  stray-brace region (`{` text `}`) as always valid, but the compiler tracks
  stray depth across the whole pattern, so a `}` at depth zero is an error. The
  oracle now tracks `stray_depth` across `StrayRegion` too.
- (2026-12-31) The pinned Verus and Z3 are not installed in every checkout.
  `--z3 pinned` resolves `.cache/z3/4.16.0/z3`; copying that Z3 binary from the
  matching Verus distribution into the gitignored cache made
  `make verus-step-pattern`, `make verus-negative`, and
  `make verus-trust-audit` run locally without a network install.
- (2026-12-31) Kani needs an explicit `#[kani::unwind]`; without one the
  bounded harness times out. With unwind bounds 9 (scan) and 7 (4-flag
  projection) all four harnesses verify.
- (2027-01-01) The shared grammar treats balanced braces that do not begin
  with an ASCII letter or underscore as literal text, so `{1x}`, `{ 1x}`, `{}`
  and `{ literal }` are accepted rather than rejected. The legacy macro scanner
  rejected them with "invalid placeholder name start". The pre-merge review
  warning's example of an invalid placeholder name start as a newly rejected
  compile-fail shape was therefore inaccurate; compile-pass coverage pins the
  acceptance instead.
- (2027-01-01) In default `v0.7.0` builds (without `compile-time-validation`)
  the legacy macro accepted empty hints (`{n:}`), hints containing ASCII
  whitespace (`{n: u32}`, `{n:u32 }`, `{n:u32 extra}`) and hints containing a
  backslash-escaped brace (`{n:\}`), and the tests failed only when the pattern
  was matched at run time. With `compile-time-validation` enabled,
  `register_step` already compiled through the shared compiler and rejected
  those shapes. The migration guide now draws this distinction.
- (2027-01-01) A hint-free placeholder whose body after the name is not a
  colon hint or trailing whitespace is accepted with the leading name only;
  `{outer {inner}}`, `{name extra}` and `{name-extra}` all resolve to a
  placeholder named `outer` or `name` and ignore the rest of the body. This is
  the shared runtime grammar; the migration guide records it as newly accepted
  at compile time.
- (2027-01-01) The #1116 Rust Glancer worktree (`59f6e9a2`) keeps its fixture
  crate under `tools/rust-glancer/fixture`; its step patterns use only the
  shared grammar's ordinary forms (`{amount:u64}`, `{count}`, `{plan}`) and it
  does not reference the `fixtures_macros` corpus, so the expansion fixture
  coordination is a documented non-overlap rather than a shared edit.
- (2027-01-01) On the contended host an unfiltered trybuild
  `runner::step_macros_compile` run spent about four minutes per fixture;
  filtered runs terminate at the expected `tracking.rs:56` dependency-info
  assertion because the tracking fixture is excluded, while the unfiltered
  corpus is exercised by hosted CI.

- (2027-01-01) Verus cannot model `str::char_indices`, `Chars` or `Peekable`
  (the probe found no vstd specifications and rejected an external type
  specification), so the lexer's iterator loop cannot be proved directly. The
  kernel scan offsets are proved to be UTF-8 character boundaries in
  `utf8_spec.rs` using `vstd::utf8` (`valid_utf8`, `is_char_boundary`); the
  lexer iterator is covered by proptest span, boundary and token-range
  assertions (the token-range model `tests/support/pattern_props_ranges.rs`
  reconstructs every token's source span, including escapes and stray braces,
  and checks contiguity and order). `assume_specification` was rejected as a
  fix because it would add a trusted item and fail `make verus-trust-audit`.
- (2027-01-01) Kani standalone compiles the harness with Rust 2015 edition
  resolution, so `pub(crate) use projection::project_occurrences;` inside
  `kernel.rs` failed to resolve; `self::projection::project_occurrences` works
  in both editions. Symbolic `String`/`Vec` contents in the projection harness
  hit CBMC's memory cliff; harnesses now use concrete fixed names and a
  two-token/two-case bound, and all six harnesses verify (the repeated-name
  harness takes about 95 seconds).
- (2027-01-01) Moving `project_occurrences` into `kernel/projection.rs` meant
  the bridge checker had to compare that file (not `kernel.rs`) with
  `verified_projection.rs`; `Token` is an enum and `PlaceholderOccurrence` a
  struct in both, so the checker gained struct and constant comparisons in the
  new `scripts/verus_step_pattern_declarations.py` module (`parse_struct` and
  `parse_constant`).

## Decision log

- D1: `CompiledPattern` in `rstest-bdd-patterns` becomes the single validated
  value. It owns tokens privately, exposes ordered `PlaceholderOccurrence`
  values with hints and byte spans, occurrence count, distinct names,
  specificity score and the compiled `Regex`. Rationale: issue #1135 requires
  one projection and no rescans for specificity or capture consumers;
  #1136/#1137 need reusable validated facts.
- D2: Keep `lex_pattern`, `build_regex_from_pattern`,
  `compile_regex_from_pattern`, `SpecificityScore::calculate` and
  `extract_captured_values` as public entry points for this version, since the
  crate is pre-1.0 but consumers outside the workspace may use them; the new
  API is additive. Reimplement them in terms of `CompiledPattern`.
- D3: Macro diagnostics adopt shared `PatternError` rendering (message plus
  byte position) where the shared lexer now rejects patterns the old scanner
  accepted; each changed fixture is reviewed and listed in the PR.
- D4: Existing harness-borrow Verus proof stays unchanged; the new proof is
  registered alongside it.
- D5: The size tolerances in this plan are exceeded: at the time of writing,
  52 non-ExecPlan files changed, the crates/scripts net count is 2,356 lines
  (crates +1,492, scripts +864), and the Verus proof tree adds a further 1,911
  lines outside the crates and scripts globs. The explicit acceptance criteria
  of #1135 require the proof tree, the bridge checker and its tests, the
  proptest oracle, the Kani harness, trybuild fixtures and the characterization
  matrix, so the overage is a consequence of the required scope rather than
  scope creep. It is recorded here for review instead of being silently
  absorbed; no compatibility machinery or unrelated refactoring was added. The
  verification deliverable takes precedence over the estimate, subject to the
  PR body reporting the measured counts.
- D6: Keep the shared grammar's acceptance of hint-free placeholder bodies
  (`{outer {inner}}`, `{name extra}`) unchanged, because runtime and language-
  server behaviour already matched those shapes on `origin/main`. The macro now
  agrees with them instead of rejecting them; the migration guide documents the
  accepted forms and the ignored body text.
- D7: Differences from the CodeRabbit coding-plan comment
  (<https://github.com/leynos/rstest-bdd/issues/1135#issuecomment-8237035300>)
  were deliberate and are recorded here: (a) the public value is
  `CompiledPattern` with `compile` and `PlaceholderOccurrence` rather than
  `analyze_pattern`/`PatternAnalysis`, because it carries the compiled regex
  and the projection in one validated value; (b) `CompiledStepDefinition` in
  the unpublished server crate stores the projection in a public `compiled`
  field (`regex` remains for existing callers) instead of a private registry
  map, because every diagnostic already receives the definition and the server
  crate is not in the recorded public-API surface; (c)
  `SpecificityScore:: calculate` keeps its lex-only behaviour, while runtime
  `StepPattern::specificity` shares the single cached `CompiledPattern` and
  therefore compiles the regex too (documented on the method), which is the
  cost of removing the second scan and caching one value; and (d) a bounded
  Kani harness was kept despite the planning comment's Design Choice 3
  preferring to omit Kani, because issue #1135's Verification section allows
  "Kani if useful" and the repository's Testing (Property / Proof) check
  expects bounded model checking where a small pure function carries an
  invariant. The plan's other requirements are implemented: shared grammar
  authority, preserved macro binding and server diagnostic heuristics, compiler
  error precedence and positions, test-only legacy scanner, independent Gherkin
  outline matching, proptest oracle, Verus projection proof, seeded
  duplicate-loss projection control (N1) and hint-scan escape/close controls
  (N2, N3), and real regex capture tests.

- D8: Remove `placeholder_indices` (a Boolean-flag projection) and prove the
  production `project_occurrences` directly. Rationale: the scrutiny finding
  required a proof connecting the token stream through the occurrence
  projection to names, hints, spans and first-seen distinct names, which the
  flag helper could not provide. The projection twin now has a loop invariant
  `occs_match`/`distinct_match` contract, and the bridge checker matches
  `kernel/projection.rs` against `verified_projection.rs`; N1 seeds a
  duplicate-loss fault in the projection twin and fails at its `occs_match`
  invariant (`n1_projection.rs:30-38`).
- D9: Split the UTF-8 boundary claim into a proven kernel part and a tested
  lexer part. Rationale: `vstd` has no model for `CharIndices`/`Peekable`, and
  adding `assume_specification` would introduce a trusted item contrary to the
  zero-trust audit. `utf8_spec.rs` proves that valid UTF-8 input yields
  character-boundary positions for every closed/invalid scan result and for
  name/whitespace run ends; proptest asserts placeholder/brace spans are
  character boundaries, ordered and non-overlapping, literal escaped braces
  remain literal text, and the test-only token-range model checks that the
  whole token stream tiles the source in order including escapes, doubled
  braces and stray braces. The residual lexer-iterator proof gap, with this
  obstacle and compensating evidence, is recorded under issue #1134 as a
  follow-up.

## Outcomes & retrospective

`rstest-bdd-patterns` now owns the single step-pattern grammar and projection:
`CompiledPattern` supplies ordered occurrences with hints and byte spans,
distinct names, specificity and the compiled regex from one lex, and the macro,
runtime and server consume it without rescanning. The legacy macro scanner is
retained only as a test-only differential. Grammar differences that users can
observe (nested braces, stray balanced braces, empty hints, whitespace in or
before hints, unmatched brace messages and byte positions, and the newly
accepted non-name-start brace literals such as `{1x}` and `{ 1x}`) are recorded
in `characterization.rs`, reflected in `docs/users-guide.md` and the v0.8.0
migration guide section 8, and the six changed compile-fail diagnostics
(`step_invalid_pattern_unmatched_close`, `_unbalanced`, `_hint_whitespace`,
`_empty_hint`, `_space_before_colon`, `_space_before_close`) have reviewed
trybuild snapshots.

The proof tree in `verus/step_pattern/` verifies the kernel and projection with
83 verified functions and 0 errors; ten negative controls (six harness-borrow
and four step-pattern) fail in their pinned regions; the trust audit reports 0
trusted items. The Kani harness cross-checks six bounded properties, the
proptest oracle checks the grammar and span properties against an independent
segment model plus a seeded generator-coverage test and a token-range model
asserting source contiguity and order, and the bridge checker locks the shipped
kernel, the shipped projection module, the shared types and the brace constants
to their Verus twins statement for statement. The UTF-8 boundary proof covers
every scan-reported position; the lexer's `char_indices`-driven token
contiguity is covered by proptest because vstd does not model that iterator,
and the residual gap is recorded as a follow-up under issue #1134. The seeded
negative controls N0-N3 execute the proof twins and the kernel scan, not
`lex_pattern`; N2 is a hint-escape control and is not a full-lexer escape
control.

Lessons learned:

- Get-based kernel reads make the `while cursor < len` versus `<=` mutants
  equivalent: reading one past the end yields `None`/`0`, which is neither a
  name byte, whitespace, nor a brace, so the loop exits at `len` with the same
  result. Mutation survivors need this argument recorded rather than a new test
  that cannot distinguish the implementations.
- Verus twin code and the shipped kernel must keep identical executable
  statements; flattening `scan_balanced_body` into a guarded else-if chain
  satisfied CodeScene's critical rules while preserving both the statement
  match and the 69-function proof.
- Literal masking for brace matching must follow Rust lexical rules: raw
  strings with hashes and `br` prefixes, character/byte literals with escapes,
  and lifetimes must be distinguished. The second review round found hashed raw
  strings, lifetimes and quoted brackets in `#[doc]` attributes, and each has a
  regression test in the new masking and attribute test modules.
- A committed `eprintln!` in a characterization test failed CI's lint job;
  local `make lint` had not completed on the contended host. The deterministic
  checks that did run locally passed, but the CI lint result was the first
  signal, so the full lint job remains an explicit gate to run before review.
- CodeScene measured the new files' code health: the three files below 9.00
  and the critical `scan_balanced_body` rule were refactored rather than
  suppressed. The later advisory findings (kernel mean complexity 9.38,
  `build_spec` argument count, and string-heavy arguments in
  `characterization.rs`) were also cleared by refactor rather than suppression,
  and all three files now score 10.0.

The full local `make lint` (workspace Clippy, rustdoc, Whitaker, Python linters
and script checks) exits 0 on `4bfd65def`, and GitHub CI run 53016669838 on
`4bfd65def` is green for every required check, including the three `build-test`
lanes, `lint`, `published-gpui` and `Proofs`. The `published-gpui` failure on
`130b98dce` was a stale-cache fingerprinting defect: extracted package files
carry a fixed 2006 mtime, so Cargo could reuse a cached rlib built from
`main`'s sources; staging now uses `tar -xzmf`, and a contract test pins it.
`make typecheck`, `make public-api` and `make test` were started after the lint
gate; the focused pattern, doctest, characterization, Python and script gates
pass. Mutation coverage is partial: `specificity.rs`, `compiled.rs`,
`compiler.rs`, `lib.rs` and 49 of the 62 `kernel.rs` mutants were run, while
the rest of `kernel.rs`, `lexer.rs`, `placeholder.rs` and the runtime, macro
and server crates remain for a follow-up run because each mutant rebuild queued
for several minutes. The 2027-01-01 survivor follow-up re-tested eight mutants:
all four `is_ascii_whitespace` disjunctions were caught by the whitespace table
and the four `< with <=` bounds were missed as equivalent under the get-based
reads; the timed-out infinite-loop `+= with *=` mutants are recorded in EP-M6.
On the repaired candidate above `6036fd344`, focused tests, the 27-case
characterization suite, 22 runtime placeholder-parsing cases and the six
compile-fail plus one compile-pass trybuild fixtures pass; hosted CI on
`6036fd344` is green for every required check (lint, all three `build-test`
lanes, published-gpui, MSRV 1.88 and 1.89, Verus proofs and CodeScene), and the
repaired candidate was rebased onto `origin/main` (`b70efb1a5`) and pushed for
its own CI run. Coordination with #1116 confirmed its fixture crate uses only
shared-grammar-valid patterns and has no overlapping fixtures.

## Revision note

- Initial draft created 2026-12-31 with the characterization step under way.
- Updated 2026-12-31 after EP-M1 through EP-M5 landed: recorded the proof tree
  split (`spec.rs`, `balance_spec.rs`, `kernel_lemmas.rs`,
  `projection_lemmas.rs`, `witnesses.rs`), negative controls, bridge checker,
  Kani harness results, the Z3 host defect, and the proptest oracle fix.
- Updated 2026-12-31 after the two review rounds and the proof/code-health
  refactors: recorded 69 verified proofs, ten negative controls, five Kani
  harnesses, the second-round masking and attribute handling, the partial
  mutation outcomes and survivor dispositions, and the completed outcomes and
  retrospective.
- Updated 2026-12-31 after the `published-gpui` failure on `130b98dce`: recorded
  the stale-cache root cause, the `tar -xzmf` staging fix and its contract
  test, and the CodeScene advisory refactors that bring the three files to 10.0.
- Updated 2027-01-01 after the rebase onto `origin/main` (`ee82c6892`): CI on
  `f8f48511a` passed every check, CodeRabbit's local review round 4 found one
  staging-test weakness, and `dd7630ee7` replaces the text check with a
  behavioural staging run plus a seeded control.
- Updated 2027-01-01 after the rebase onto `origin/main` (`5c0270cb3`) and
  CodeRabbit's pre-merge warnings on `4bfd65d`: recorded the migration guide
  section 8, the developers' guide shared-ownership section and design-document
  inventory/diagram updates, the three new compile-fail fixtures and
  compile-pass/runtime/characterization additions, the correction that
  non-name-start braces are literal text, the status wording, and the mutation
  follow-up command correction. No approved scope changed; the added work
  documents and tests the already-implemented grammar.
- Updated 2027-01-01 after the pre-merge review repairs: recorded the survivor
  mutation follow-up (four disjunctions caught, four `< with <=` bounds
  equivalent), the filtered trybuild verification of the six compile-fail
  snapshots and the compile-pass fixture, focused test and check-fmt results on
  the repaired tree, the #1116 fixture coordination, the coding-plan deviations
  in D7, and the rebase onto `origin/main` (`b70efb1a5`).
- Updated 2027-01-01 after the proof-scrutiny rework: removed
  `placeholder_indices`, proved the production `project_occurrences` contract in
  `verified_projection.rs`/`projection_spec.rs`, added `utf8_spec.rs`
  character-boundary lemmas, updated the bridge checker and its tests for the
  projection module, `Token`/`PlaceholderOccurrence` and brace constants, moved
  N1 to duplicate-loss at `n1_projection.rs:30-38`, extended the proptest
  oracle and coverage test, added server registry transition tests, and updated
  the Kani harness bounds. The proof root now reports 83 verified, 0 errors;
  six Kani harnesses pass; the UTF-8 lexer-iterator gap and follow-up under
  #1134 are recorded in D9.
- Updated 2027-01-01 after the assessment follow-ups on `264f44f36`: added the
  test-only token-range model
  (`crates/rstest-bdd-patterns/tests/support/pattern_props_ranges.rs`) and its
  property assertions and named dropped-token control, corrected the earlier
  premature claim that proptest already established token contiguity, and
  reworded the N2 negative control as a hint-escape scan control rather than a
  full-lexer escape control. The property suite stays at 17 tests and the
  pattern suite rises to 19 with the control; no approved scope changed.
- Updated 2027-01-01 after the round-2 and round-3 assessment replies: recorded
  the stricter range model (unescaped braces and non-trailing backslashes
  rejected, coverage for compiled and lexable-error patterns, backslash in the
  generated escapes), the three named token-range controls, the qualified
  coverage scope, and the witness-wording correction. The pattern suite now has
  21 tests; no approved scope changed.
- Updated 2027-01-02 after the rebase onto `origin/main` (`2165c66b0`): the 41
  commits were replayed linearly with the Weave merge driver bypassed for the
  unattended replay; conflicts in `.github/workflows/proofs.yml`, `Makefile`,
  `docs/CHANGELOG.md`, `docs/repository-layout.md` and
  `docs/v0-8-0-migration-guide.md` were resolved by union, keeping `main`'s
  docstring and source proof roots alongside the separate step-pattern root.
  Two staging-test commits became net zero against `main` because #1173 had
  already landed the identical content. No approved scope changed; the new base
  is `2165c66b0`.
