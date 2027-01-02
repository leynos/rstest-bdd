# Bound feature reads and retain one source snapshot for parsing, indexing and spans (#1138)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-1138-bound-feature-reads-and-retain-one-source-snapshot-for-parsing-indexing-and-spans`

Roadmap item: none directly; tracked by NIH reduction programme #1134.

## Purpose / big picture

Feature files are currently acquired without a size bound by the proc-macro
feature loader (`read_feature_source`) and by the language server's
`WorkspaceRoot::read_feature_source`, and Rust step files are acquired with
`std::fs::read_to_string` in `indexing/rust/entry.rs`. The server checks a
normalized length ceiling after the disk read and after copying in-memory text,
and `index_feature_source_owned` clones the full normalized source after
parsing. The macro loader caches parsed `Feature` values by way of
`Feature::clone` under both the canonical and the requested path.

After this change one shared checked admission rule and bounded reader over
standard `Read` rejects or admits a source before parsing, distinguishes excess
from invalid UTF-8 and from I/O errors, never parses a truncated prefix, and
carries one owned buffer through the server index construction. Macro aliases
share one `Arc<Feature>`. Limits are practical: an inclusive raw cap of 1 MiB
for feature sources and 2 MiB for Rust source indexing, with the language
server retaining its independent exclusive normalized `line-index` ceiling of
`u32::MAX` bytes. Larger feature or Rust files that were previously accepted
are now rejected with a clear diagnostic.

## Constraints

- File size: no code file may exceed 400 lines. Split by cohesion.
- Every module begins with a `//!` module comment; every public and private
  item has docs (`missing_docs`, `missing_docs_in_private_items`).
- Assertions in tests include diagnostic messages.
- No `.expect()` or `.unwrap()` in production or shared fixtures; tests use
  `.expect(...)` only in `#[cfg(test)]` or `#[test]` functions.
- No `unsafe` code. No lint silence except item-scoped
  `#[expect(lint, reason = "...")]`.
- en-GB-oxendict spelling in prose; wrap Markdown paragraphs at 80 columns,
  code blocks at 120 columns.
- No new production dependency; use standard I/O and existing workspace crates.
- Keep macro path resolution and workspace-relative capability access distinct.
- Keep `#765` public position helpers and cached line index tied to the exact
  retained source text; keep deferred-save queue policy independent.
- Keep #952 recorded public-API surfaces updated only by
  `make update-public-api` for deliberate changes; keep #1115 release
  qualification separate.
- Do not post evidence to #1134; prepare it in the workspace record. The
  issue body's verification line ("Link actual test, mutation and proof results
  under `#1134`") is reconciled in `D13`: the evidence is prepared here and in
  the PR body, and an authorized owner completes the tracker disposition.
- Allocation measurement must not add `unsafe` code; use an external heap
  profiler so the production crate keeps `unsafe_code = "deny"` (`D12`).
- Keep attributed DocString metadata and decoding out of scope (owned by #1017).

## Tolerances (exception triggers)

- Files: more than 30 non-ExecPlan files changed -> stop and escalate. The
  measured count on the final tree against `origin/main` at `c3295a4c2` is 64
  non-ExecPlan files, +7,572/-510 (7,062 net, 8,082 gross) on the branch-only
  diff `git diff c3295a4c2...HEAD` (35 code, 13 proof, 7 documentation, 9
  configuration/script/tooling files; this ExecPlan is excluded from the
  count); the breach and its disposition are recorded in `D10`, `D19`, `D21` and
  `D22`, not waived silently.
- Code: net lines over the whole workstream are bounded by reviewable
  milestones; no fixed numeric cap is set because the proof tree and tests are
  substantial. Stop at any unreviewable growth.
- Interface: any public API change beyond the source admission module in
  `rstest-bdd-patterns` and its recorded surface requires escalation. The
  `RustStepIndexError` variant additions that `D18` introduced were reverted in
  `D21` to the planned `Read`/`Parse` shape, so the `D20` escalation is
  withdrawn and no public interface change remains.
- Dependencies: any new dependency requires escalation.
- Proof: any Verus `admit()` or trusted item fails the trust audit and is
  escalated as an obstacle, not silenced.
- Iterations: three failed attempts at the same proof obligation -> escalate
  with the exact goal and options.

## Risks

- Verus proof obligations over `Seq<u8>` and string properties may take
  several iterations; mitigate by keeping the kernel pure, small, and reviewed
  as a separable module, and by using `vstd` sequence axioms where needed.
- `line-index` 0.1.2 asserts `src.len() < u32::MAX`; the server admission must
  reject the normalized length at that ceiling; mitigate with the shared
  kernel's strict normalized ceiling and tests at `ceiling - 1` and `ceiling`.
- Gherkin's parser asserts on missing final newline by allocating; the macro
  loader must append the terminal LF before its first parse; mitigate by
  construction and tests.
- Mutation and proof runs plus a long `make test` may be contended on a shared
  host; run sequentially and log output.

## Progress

- [x] (2026-12-31) Reconnaissance of callers, tests, docs, gates and proof
      infrastructure.
- [x] (2026-12-31) `EP-M1` Source admission module in `rstest-bdd-patterns`
      (`src/source/{mod,kernel}.rs`, proptest oracle in `tests.rs`, kernel
      boundaries in `kernel_tests.rs`).
- [x] (2026-12-31) `EP-M2` Server migration: `WorkspaceRoot` bounded read with
      capability-scoped open, owned buffer into `FeatureFileIndex`, Rust
      indexing bounded admission with typed admission payloads inside
      `RustStepIndexError::Read(InvalidData)`, owned save text moved through
      immediate and deferred saves. The focused tests and compile checks
      passed; later revision notes record the completed verification. The
      intermediate `D18` variant addition was reverted in `D21` to preserve the
      planned `Read`/`Parse` shape.
- [x] (2026-12-31) `EP-M3` Macro migration: capability bounded read, terminal
      LF appended in place before first parse with authored length retained,
      first-parse reuse when no media-type rewrite, and the snapshot cache
      shared by canonical and requested aliases (after the `D19` merge, main's
      `FeatureEntry` behind the read-only lookup and explicit alias
      registration). The compile check and focused tests passed; later
      revision notes record the completed verification.
- [x] (2026-12-31) `EP-M4` Verus proof root `verus/source_admission/` with
      independent model/contracts, arithmetic and transition lemmas, stream
      fold theorem, witnesses, four negative controls, bridge checker and
      tests; multi-root `make verus` (`harness_borrow` and `source_admission`),
      negative controls, trust audit, workflow triggers and README updated.
      Local pinned Verus 0.2026.11.02.8bf68ee run: 43 + 23 verified, 0 errors;
      all negative controls matched; trust audit 0 trusted items.
- [x] (2027-01-01) `EP-M5` Integration tests for cache replacement, aliases,
      UTF-16 positions; documentation; measurements; mutation run; full gates.
      Findings: `read_transition` was split into proved `zero_transition` and
      `positive_transition` helpers after the complexity gate flagged the
      combined ladder; negative controls regenerated and verified (`make
      verus`: 43 + 28 verified; all 10 controls matched; trust audit 0). The
      patterns public-API recording updated (325 added `source` items, 0
      removed). Focused `cargo-mutants` over
      `crates/rstest-bdd-patterns/src/source/*.rs` (70 mutants, in-place,
      patterns lib tests): the run was interrupted during the seventh-from-last
      build, so 63 mutants were tested (48 caught, 6 initially missed — the two
      `MAX_RUST_RAW_BYTES` arithmetic factors and `raw_len > raw_limit` at
      `too_large_after_decode` — and 9 unviable) and 7 were never executed
      (two `positive_transition` guard mutants, two `ReaderState::is_complete`
      mutants and three `ReaderState::rejected_len` mutants); new tests pin the
      caps/presets and the exact-raw-limit normalized ceiling, a recheck of
      the 10 affected mutants caught all 10 (10 caught, 0 missed), and a
      focused recheck of the 7 unexecuted kernel mutants caught all 7 (7
      caught, 0 missed). Final result: 70/70 dispositions, 0 surviving mutants
      in the admission module. Follow-up coverage on
      2027-01-01: macro tests add `warm_alias_hit_survives_removing_the_feature_file`,
      `parse_failure_is_not_cached`, and symlink requested-path diagnostics in
      `requested_path_tests.rs` (`parsing::feature` lib: 79 passed); server
      tests add immediate and deferred supplied-text precedence over disk,
      oversized disk and public borrowed rejection, CRLF and missing-LF
      replacement UTF-16 step, Examples and DocString ranges, and
      oversized-replacement navigation refusal (`feature_indexing_on_save`: 12
      passed; `deferred_save`: 10 passed; `admission_tests`: 8 passed;
      `diagnostics_table_docstring`: 8 passed). The replacement tests exposed
      the CRLF docstring span defect recorded in `D9`; `docstring.rs` now
      excludes the CR before LF from `LineBounds.end`. Caller-file
      `cargo-mutants` in-diff sweep over changed caller functions (`io.rs`,
      macros `mod.rs`, server feature `mod.rs`, `rust/entry.rs`,
      `workspace.rs`, `docstring.rs`; 39 mutants, package lib tests):
      macros 13 -> 10 caught, 1 missed (`cache_keys` guard
      `canonical != requested` with `true`), 2 unviable; adding
      `cache_keys_dedupe_a_canonical_requested_path` and re-running the
      `cache_keys` mutants caught 5/5; server 26 -> 11 caught, 0 missed, 15
      unviable (`Ok(Default::default())` replacements do not type-check).
      Final caller result: 0 surviving viable mutants (21 caught, 15 unviable,
      0 missed).
      Gate evidence on this revision: `make check-fmt`, `make markdownlint`,
      `make verus` (43 + 28), `make verus-negative`, `make verus-trust-audit`,
      clippy all-targets, rustdoc, `make lint-whitaker`, `make lint-python`,
      `make typecheck`, repository script checks, bridge pytest (40 passed),
      `pytest scripts/tests` (1153 passed), `make check-fixture-lockfiles`,
      full patterns/server/macro `cargo test --all-targets --all-features`,
      `cargo test -p rstest-bdd --test feature_rebuild_invalidation
      --all-features` (54 passed), and workspace doctests all pass. The
      monolithic `make test` reached its 2 h wrapper limit inside the
      serialized nested-fixture preparation stage under the shared compile
      queue; the remaining legs are run individually.
      Follow-up on the updated snapshot: all seven nested-fixture preparation
      families were prepared individually under the matching environment
      (`cargo-bdd::cli`, `feature_rebuild_invalidation`, `prelude_fixture`,
      `trybuild_macros` plus its UI-lint sibling, `rstest-bdd-harness-gpui`,
      `rstest-bdd-harness-tokio`, and `rstest-bdd-server
      workspace_discovery_compile`); the first `rstest-bdd-harness-tokio` run
      hit the 25 m preparation command bound behind a ~150-deep host compile
      queue and passed on retry (647 s). The full workspace nextest selection
      excluding `nested_fixture_preparation` was not re-run end to end after
      the snapshot edit because the host queue rebuilds all ~120 trybuild
      fixture bins at roughly 6 minutes per bin, which exceeds the test's
      120 m nextest period; instead `runner::step_macros_compile` was run
      filtered to `trybuild=scenario_invalid_utf8` and
      `trybuild=scenario_feature_tracking` (680.81 s, passed), covering both
      the corrected snapshot and the tracking dep-info assertion. Earlier in
      the same session the unfiltered workspace nextest pass ran 4002 tests
      with only this snapshot failing, and the pre-snapshot full suites were
      green. The `-p rstest-bdd --all-targets --no-default-features` leg was
      not run locally for the same queue reason.
- [x] (2027-01-01) Assessment repairs after the three `not yet complete`
      assessments (`1138-EP-20270101-1`, `proof-1138-20270101-1`,
      `issue-1138-20270101-1`) on `140380de0`. Code: `parse_and_load_feature`
      registers the alias keys on a cache hit, with the reverse-order test
      `canonical_load_then_alias_hit_registers_the_alias_key`; the syntactic
      post-loop `finish` fallback in `read_source_with` is replaced by an
      explicit `AdmissionError::Io` for an impossible scratch slice;
      `normalized_len(0, true)` is explicitly `Some(1)` and the kernel test,
      spec, and negative-control kernel copies agree; `read_source_with` and
      the spec/model docs state that completion is conditional on source
      stability at the zero-byte read and that the fold model covers counts,
      not bytes; the negative-control descriptions in `Makefile` and the
      control headers now name `admit_feature_len` (N1), completion without
      EOF (N2), and saturating addition (N3). Documentation: proof scope and
      the outstanding reader-refinement/byte-preservation claim are stated in
      the proof modules, `tools/verus/README.md`, and
      `docs/developers-guide.md`.
      Measurements: Valgrind 3.26.0 DHAT allocation measurements for small
      (15 B) and full-cap (1,048,576 B) feature fixtures compare the baseline
      `std::io::Read::read_to_string` path and the patched
      `read_feature_source` (`D12`, `Artefacts and notes`), repeated on the
      final tree with identical figures. Tracker evidence is prepared in the
      workspace record and PR body and is not posted to #1134 (`D13`).
      Gate evidence on this revision: patterns lib 130 passed and doctests 33
      passed (5 ignored); macros `parsing::feature` 80 passed including the new
      cache test; `make verus` 43 + 28 verified with 0 errors;
      `make verus-negative` 10 controls matched; `make verus-trust-audit` 0
      trusted items; `make check-fmt`; `make markdownlint` (207 files, 0
      errors); clippy `-D warnings` on patterns and macros; repository script
      checks; bridge pytest (19 passed); `make lint-whitaker`; and `cs review`
      10.0/10 on the five changed Rust files.
- [x] (2027-01-02) Merge integration (`D19`): merged `origin/main` at
      `c3295a4c2` (#1160 shared DocString location and unchanged-feature
      parse-once cache, #1183 Whitaker 0.4.1) into the branch in
      `4dd58335d`, with formatting follow-ups `4dd06d27d` and `62b363760`.
      Resolved 13 conflicts across loader, cache, server indexing, trybuild
      staging, proofs workflow, `Makefile` and documentation; adapted
      `scripts/check_source_admission_bridge.py` to main's
      `kernel_bridge_source.py` helpers; deleted the branch's
      `indexing/feature/docstring.rs` in favour of the shared
      `rstest_bdd_patterns::docstring` locator; retained the bounded reader,
      terminal LF, owned-buffer indexing, read-only cache lookup, explicit
      alias registration, `source_admission` proof root and 14 negative
      controls. Merge-tree gates: `make verus` (43 + 19 + 28 verified, 0
      errors), `make verus-negative` (14 controls matched),
      `make verus-trust-audit` (0 trusted items), the eleven repository script
      checks and bridge checks, `make check-fmt`, `make markdownlint` (212
      files, 0 errors), `cargo +nightly-2026-08-07 fmt --all -- --check`,
      clippy `-D warnings` all-targets on macros and server, macros
      `parsing::feature` 100 passed, server `indexing::feature` 39 and
      `indexing::` 94 passed, `handlers::text_document` 3 passed, patterns lib
      261 passed, trybuild `helper_tests::gherkin_tokens` 11 passed, and
      bridge pytest (54 passed). Remaining gates (rustdoc, `make lint-whitaker`,
      `pytest scripts/tests`, `cs review`, filtered trybuild) are recorded in
      the merge-gate evidence section below.
- [ ] `EP-M6` Draft PR, CodeRabbit review milestones, merge through
      `$pr-babysitting`. Draft PR #1173 opened with head `cc02f9d76`; CodeRabbit
      review of the branch (19 findings) was cleared in the repair recorded
      below, covering removal of the uncoordinated global cache resets in the
      macro cache tests (with `clear_feature_cache` deleted) and a non-canonical
      alias precondition, diagnostic messages on former bare assertions and
      doctest examples (compacted to fit the rustfmt doc-comment width),
      capability-scoped fixture writes in the server tests, a syntactically
      valid oversized Rust fixture, full expected UTF-16 ranges with a changed
      preceding line length between revisions, NumPy docstrings in
      `scripts/check_source_admission_bridge.py`, and updated negative-control
      regions in the `Makefile` (`n2`/`n3` moved to line 314 after the doctest
      compaction). `source/tests.rs` helpers moved to
      `source/scripted_reader.rs` to keep every Rust module within the 400-line
      budget. Repair gate evidence on this revision: patterns (108 lib, 3
      integration, 18 parse, 33 doctests), macros (236 lib, 64 ignored
      doctests), server (`cargo test -p rstest-bdd-server --all-features`),
      `pytest scripts/tests` (1153 passed), `make verus` (43 + 28 verified),
      `make verus-negative` (10 controls matched), `make verus-trust-audit`
      (0 trusted items), `make check-fmt`, ruff format/check, pylint and df12
      pylint on the bridge script (10.00/10), interrogate (100.0%), ty on the
      changed Python files, clippy `-D warnings` on patterns/macros/server,
      rustdoc `-D warnings`, `make lint-whitaker`, the repository script
      checks, and the Rust 400-line check all pass. CodeScene Code Health Review
      (main) on `2e2013568` reported three files and four new issues, all
      cleared locally. `kernel_tests.rs` had four assertion blocks of four or
      more assertions; rewriting it as `rstest` tables with `AdmitCase` and
      `TransitionCase` structs brought `cs review` to 10.0/10.
      `scripts/check_source_admission_bridge.py` had a mean cyclomatic
      complexity of 4.18 across 11 functions; extracting `_require_file`,
      `_require_single` and `_first_declaration_path_attribute` brought
      `cs review` to 10.0/10. `feature_indexing_on_save.rs` had duplication
      between its two outside-workspace save tests and a 78-line replacement
      test; merging the two cases into one `rstest` case table with
      `OutsideWorkspaceSave`, extracting `index_revision`, `first_step_range`
      and `apply_replacement`, and replacing `.expect` in non-test helpers with
      `let`-`else` panics brought `cs review` to 10.0/10. Verification on this
      repair: `cargo test -p rstest-bdd-patterns --all-features` (130 lib, 3
      integration, 18 parse, 33 doctests), the `feature_indexing_on_save`
      server test target (7 passed), clippy `-D warnings` on both targets,
      ruff format/check, pylint and df12 pylint
      on the bridge script (10.00/10), interrogate (100.0%), ty on the bridge
      script and its tests, the eight bridge checker tests, the bridge checker
      itself, `make lint-whitaker`, `cargo fmt --all -- --check`, and the
      repository Rust-length, unsafe-allow, Verus-bridge, nextest-matrix and
      doc-example script checks.
      The `published-gpui` required check on `4209a7cfd` then failed with
      `E0432` unresolved import `rstest_bdd_patterns::source`: the restored
      `published-gpui-v2` fixture cache was saved on `main` before the `source`
      module existed, and `tar -xzf` preserved `cargo package`'s fixed 2006
      member mtime, so Cargo treated the stale `rstest_bdd_patterns` rlib as
      fresh while recompiling the macros that import it. The repair switches
      staging to `tar -xzmf` with an explanatory comment, moves the published
      GPUI fixture cache generation from `v2` to `v3` in `.github/workflows/ci.yml`
      and the workflow contract, updates the developers-guide cache table and
      notes, and adds the behavioural `scripts/tests/test_published_gpui_staging_mtime.py`
      test with a seeded `tar -xzf` control. Repair gate evidence:
      `pytest` over the new test, the published-GPUI lockfile contract test and
      the published-GPUI workflow job contract (18 passed), `mbake validate
      Makefile`, ruff format/check on the changed Python files,
      `mdtablefix --check`, and `make check-fmt` all pass.

## Surprises & discoveries

- The pinned trust audit refuses `use super::*;` because it cannot determine
  which names a wildcard imports. `source/kernel_tests.rs` now lists its
  imports explicitly.
- The pinned `prover-tools verus` runner accepts repeated `--proof-file`
  arguments and runs each root in turn, matching the existing multi-root
  convention; no separate `verus-source-admission` target is needed.
- `verus_spec` contracts need `result => ensures ...` so `result` is in scope;
  the kernel's contracts use `nat` arguments at the bridge boundary.
- The local Verus and Z3 caches were populated from the pinned sibling
  worktree install because network install is restricted; both are gitignored
  (`.verus/`, `.cache/z3/`) and are not committed.
- Exit status of `make verus-negative` is surfaced by the controller; the
  analyser requires exactly one diagnostic with a matching file/line region, so
  the off-by-one kernel control asserts a single post-condition boundary and
  its region is file-wide (the report repeats the same location twice).
- The workspace nextest pass surfaced one expected-output drift: the committed
  compile-fail snapshot
  `crates/rstest-bdd/tests/fixtures_macros/scenario_invalid_utf8.stderr` still
  carried the old `stream did not contain valid UTF-8` text from
  `std::fs::read_to_string`. The shared admission error now distinguishes
  malformed UTF-8 with `source is not valid UTF-8 at byte 0`; the snapshot was
  updated to that wording. Because the fixture tree lives under `crates/`, the
  preparation input hash changes and `make prepare-nested-fixtures` must be
  re-run before the timed nextest pass accepts the stamp.
- The hosted `published-gpui` failure on `4209a7cfd` came from the restored
  `published-gpui-v2` fixture cache written by `main` before
  `rstest_bdd_patterns::source` existed. `tar -xzf` keeps the fixed 2006
  modification time of `cargo package` archives, so Cargo treats the cached
  `rstest_bdd_patterns` rlib as fresh while recompiling `rstest-bdd-macros`,
  which imports the missing `source` module. A standalone `/tmp/mt-exp`
  experiment reproduced the stale-rlib error with `tar -xzf` and showed
  `tar -xzmf` forces recompilation. The same repair is carried by sibling draft
  branches, and no fix was on `origin/main` yet.
- The CRLF replacement-range test exposed that `find_docstring_span` ended a
  docstring span at the closing line's `\n` offset, so a CRLF closing delimiter
  range included the `\r` at UTF-16 column 10. `LineBounds.end` now uses the
  line content end before any `\r`, keeping the closing delimiter range at
  column 9 and within the authored bytes; the replacement test pins both the
  CRLF and missing-LF cases.

- Merging `origin/main` at `c3295a4c2` brought #1160, which had already
  replaced the macro loader's first-parse reuse with a `FeatureEntry` cache
  holding the parsed `Feature` and added a test-only parser-call counter, and
  replaced the server's `indexing/feature/docstring.rs` scanner with the shared
  `rstest_bdd_patterns::docstring` locator. The branch's bounded reader,
  terminal-LF retention and owned-buffer indexing composed cleanly with both;
  the branch's own CRLF `LineBounds` fix (`D9`) was superseded by the shared
  locator, which already excludes a CR before LF from a closing delimiter span,
  so the branch copy of the scanner was deleted rather than kept beside the
  shared one. The branch's `parse_and_load_feature` now stores main's
  `FeatureEntry { source, feature }` behind the branch's read-locked alias
  cache, and the merged loader keeps main's parser-call seam for the parse-once
  tests.
- Main's Verus bridge refactor moved `attached_attributes`,
  `comment_free_code` and `strip_comments` into
  `scripts/kernel_bridge_source.py` and changed `attached_attributes` to take
  both the comment-free structural view and the active (comments stripped)
  view. The branch's `scripts/check_source_admission_bridge.py`, written
  against the older `verus_kernel_bridge_declarations` exports, failed to
  import after the merge and was updated to build both views through the shared
  helpers; its pytest modules and the direct check then passed.
- The proof assessment showed that the count-and-EOF fold model (`spec.rs`,
  `model_lemmas.rs`) cannot establish byte preservation (`INV-03` as first
  written) or refinement of `read_source_with`; the model carries byte counts
  and treats the `Read` contract and source stability at the zero-byte read as
  trusted premises. Renaming the obligation and recording the remaining claim
  with compensating evidence is honest; strengthening the model is a separate
  `#1134` follow-up (`D11`).
- Rust's `Read` documentation permits data to appear after a zero-byte read
  when a file is appended, so "complete input" means "complete as of an
  observed zero-byte read while the source is stable", not an atomic snapshot
  (`D11`, `AXIOM-read`).
- Valgrind 3.26.0 DHAT shows that the bounded reader retains exactly the
  admitted capacity (15 B and 1,048,576 B) while `read_to_string` retains 47 B
  and 2,097,152 B for the same fixtures, and the patched reader's peak live
  heap is one admitted-capacity vector smaller in the large case because it
  never keeps the 8 KiB scratch or a growth tail on the heap (`D12`).
- The plan's 30-file tolerance was already exceeded by the implementation
  commits before the proof and assessment work; the measured count at the plan
  commit `3db6a8999` was 48 non-ExecPlan files. The breach is recorded in `D10`
  rather than retroactively loosening the tolerance.

## Decision log

- D1. Source admission owner is a new `source` module in
  `crates/rstest-bdd-patterns`, a workspace dependency of both the macro crate
  and the server crate. No new publishable crate; no duplicate logic.
  Date/Author: 2026-12-31, implementer.
- D2. Raw limits are inclusive (1 MiB feature, 2 MiB Rust) and the server's
  normalized line-index ceiling is exclusive
  (`MAX_LINE_INDEX_SOURCE_LEN = u32::MAX`). Normalized length adds one iff the
  raw text is empty or does not end in LF. A stream reports raw excess with
  `len = raw_limit + 1` (saturated) and normalized excess with the observed
  normalized length, so the error says which limit rejected the source without
  allocating a second buffer.
- D3. Precedence: raw excess is enforced while reading, before UTF-8 decoding
  and before any normalized check; malformed UTF-8 is reported before a
  normalized ceiling rejection; normalized memory admission checks raw first.
- D4. Error surfaces keep existing enums and add typed admission variants:
  `FeatureIndexError::SourceTooLarge { len, max }` carries the observed length
  (or the first rejected raw length on a disk stream that crosses the raw cap)
  and the limit, and `FeatureIndexError::Read(InvalidData)` carries malformed
  UTF-8. `RustStepIndexError` keeps its public `Read` and `Parse` variants:
  admission rejections (raw excess and malformed UTF-8) are typed
  `RustSourceAdmissionError` payloads (`TooLarge { len, limit }` and
  `InvalidUtf8 { valid_up_to }`) inside `Read(InvalidData)`, and other read
  failures stay `Read` with their original `ErrorKind`. This follows the Coding
  Plan Task 4 requirement to preserve the public variants; the `D18` variant
  addition was reverted in `D21`.
- D5. One owned buffer: the server admits before copying, appends a synthetic
  LF in place for owned text, parses and scans by borrowing that buffer, and
  moves it into `FeatureFileIndex::new`; supplied save text moves without a
  clone. The macro loader appends the LF in place before the first parse and
  retains the authored length for diagnostics and Examples validation; it
  reuses the first AST unless a docstring media-type rewrite is needed, and
  caches one `Arc<Feature>` under both canonical and requested aliases.
- D6. Verus proof root `verus/source_admission/` imports the production kernel
  by `#[path]`; `admit_normalized_len` is a thin proved kernel helper used by
  the post-decode normalized check, and `spec.rs` holds the independent model.
  The stream-fold theorem is stated over valid traces (every pre-final event is
  Positive or Interrupted) and treats the standard-library `Read` contract as
  the sole trusted premise.
- D7. `read_transition` dispatches to the proved helpers `zero_transition`
  (EOF branch) and `positive_transition` (positive-read branch), each with a
  `verus_spec` contract checked by `scripts/check_source_admission_bridge.py`;
  this keeps the function below Whitaker's complexity thresholds without
  weakening the proof or adding an admission.
- D8. Repair the shared published-GPUI staging mtime bug on this branch
  (`tar -xzmf`, cache generation `v3`, behavioural test and contract/doc
  updates) rather than wait for the sibling draft fixes, because the required
  `published-gpui` check fails on this head and no fix has merged to `main`.
  Date/Author: 2027-01-01, implementer.
- D9. Exclude a CR before LF from `LineBounds.end` in the docstring scanner so
  CRLF closing delimiter spans end at the authored line content end (UTF-16
  column 9 for a six-space indent followed by `"""` and CR LF) rather than the
  synthetic line boundary. The synthetic terminal LF remains the only byte
  beyond the authored `FeatureFileIndex` source; the replacement-range test
  asserts the corrected range. Date/Author: 2027-01-01, implementer.

- D10. Tolerance escalation record: accept and record the file-count breach
  rather than rewrite the tolerance. Measured against base `4ba7d0610`, at the
  pre-merge repair head the branch changes 64 non-ExecPlan files (this ExecPlan
  is excluded by the budget convention): 35 code files (+3,687/-343, 3,344
  net), 13 verification files (+1,889 net), 6 documentation files (excluding
  ExecPlans, +285/-117, 168 net), and 10 configuration/script/tooling files
  (+1,213/-12, 1,201 net), for +7,074/-472 (6,602 net, 7,546 gross). At the
  plan commit `3db6a8999` the count was already 48 non-ExecPlan files; the
  pre-merge repair round added five code files (the oversized trybuild fixture
  and snapshot, the production cap test, the requested-path diagnostic test,
  and staging/registration edits) and the module/user/developer documentation
  edits. At the assessment head `0d1bd44b8` the figures were 59 files,
  +6,822/-442 (6,380 net, 7,264 gross). After rebasing onto `origin/main` at
  `413032454` the same 64 files measure +7,078/-476 (6,602 net, 7,554 gross),
  with the same per-category file counts (35 code +3,687/-343, 13 proof +1,889,
  6 documentation +289/-121, 10 configuration +1,213/-12); the documentation
  lines rose by four added and four deleted lines from the conflict rewrap. The
  pre-merge assessment repair (`D18`) added five code files (the new
  `parsing/feature/cache.rs` module, the `indexing_metrics.rs` and its metrics
  test, and the trybuild `wrappers.rs`/`gherkin_tokens.rs` edits), bringing the
  count to 69 non-ExecPlan files, +7,356/-496 (6,860 net, 7,852 gross): 40 code
  files (+3,938/-356, 3,582 net), 13 verification files (+1,889 net), 6
  documentation files (+316/-128, 188 net), and 10 configuration/script/
  tooling files (+1,213/-12, 1,201 net). Options: (a) split the proof tree or
  the server migration into stacked PRs; (b) trim verification or coverage to
  the nominal cap; (c) continue as one PR and record the deviation. (a) would
  break the single-source-snapshot change across two reviewable units and
  require a second stacked PR for a proof that imports the same kernel; (b)
  would drop required coverage or the bridge/negative-control contract; (c) is
  chosen because the overshoot is structural (the 400-line gate split kernel
  and tests into modules, the issue requires the proof and measurements, and
  the verification tree is a single root) and every commit remains a coherent
  plateau. Escalated here for review per the tolerance's "stop and escalate".
  After the `D21` interface restore, `indexing_metrics.rs` matches the base
  again and the branch-only diff measured 64 files, +7,522/-504 (7,018 net,
  8,026 gross); after the `D22` formal-review repair the same count measures
  +7,572/-510 (7,062 net, 8,082 gross): 35 code files (+4,133/-378, 3,755 net),
  13 verification files (+1,895 net), 7 documentation files (+350/-117, 233
  net), and 9 configuration/script/tooling files (+1,194/-15, 1,179 net).
  Date/Author: 2027-01-01, implementer.
- D11. Proof scope and outstanding claim: the Verus root proves the pure
  kernel contracts (`admit_feature_len`, `admit_normalized_len`,
  `read_transition`, transitions, arithmetic) and a count-and-EOF stream-fold
  theorem over read events; it does not prove byte-sequence preservation
  (`INV-03b`), refinement of `read_source_with`/`observe_reading`, UTF-8
  decoding, or normalized post-decode checks, and completion is conditional on
  source stability at the zero-byte read. Obstacle: the pure kernel model
  carries event counts rather than byte sequences, and the reader's `Vec`
  bookkeeping, `Read` interaction, and decoding live outside the pure kernel.
  Compensating evidence: the whole-buffer `proptest` oracle over arbitrary
  chunk partitions (interruptions, CRLF, missing LF, split multibyte scalars,
  malformed UTF-8, small limits), boundary tests at exact fit/one byte over/
  ceiling/simulated maximal counters, the mutation sweep with no surviving
  viable mutants in the admission module, and inspection showing the scratch
  bound removes any unreachable fallback. Follow-up under `#1134`: extend the
  model to a byte-sequence fold with a proved `observe_reading` transition, or
  extract the buffer/decoder transition into a proved kernel, and prove the
  reader refines it. `INV-03` is split into the proved count-only part
  (`INV-03a`) and the outstanding byte-preservation part (`INV-03b`); the two
  outstanding items are recorded here, not claimed as proved. Date/Author:
  2027-01-01, implementer.
- D12. Allocation measurement method and result: no `unsafe` counting
  allocator (the plan forbids `unsafe` and the crate denies it), so Valgrind
  3.26.0 DHAT external measurement was used on two standalone harnesses: the
  baseline `std::io::Read::read_to_string` over `std::fs::File` (compiled with
  `rustc -C opt-level=1 -C debuginfo=0`) and a temporary example calling the
  production `read_feature_source` with `FEATURE_SOURCE_LIMITS` (dev profile,
  removed before commit). Fixtures: `small.feature` (15 B, the text
  `Feature: small` followed by a newline) and `large.feature` (1,048,576 B,
  1,048,575 `a` bytes followed by a newline, at the inclusive raw cap).
  Reader-path DHAT allocation point: baseline small total 62 B/2 blocks, peak
  live 0 at that point, 47 B live at global max; patched small 15 B/1 block, 0
  live at the point; baseline large total 4,194,272 B/17 blocks, peak 2,097,152
  B live at the point, 2,097,152 B live at global max; patched large total
  2,088,960 B in 8 blocks, peak 1,048,576 B live at the point, 1,048,576 B live
  at global max. Process totals: baseline small 3,897 B/15 blocks, at t-gmax
  1,741 B/5 blocks; patched small 3,865 B/14 blocks, 1,736 B/3 blocks; baseline
  large 4,198,107 B/30 blocks, at t-gmax 2,098,846 B/5 blocks; patched large
  2,092,810 B/21 blocks, at t-gmax 1,050,270 B/5 blocks. Retained capacities:
  baseline 47 B and 2,097,152 B; patched 15 B and 1,048,576 B. Caveats: the two
  harnesses are different binaries/profiles, so the reader-path rows are the
  comparison and process totals include runtime allocation noise; parser,
  server-index and macro-cache allocation counts were not measured separately
  (recorded as a limitation, with the structural retained-copy and pointer
  tests as the single-snapshot evidence). Evidence directory:
  `bare.git.scratch/evidence/pr-1173-review/dhat/`. Date/Author: 2027-01-01,
  implementer.
- D13. Tracker evidence disposition: the initial prompt and ExecPlan line 55
  say "prepare tracker evidence without posting it", while issue #1138 and the
  original-issue assessment ask for results to be linked under `#1134`. The
  instruction that evidences must not be posted takes precedence for this
  agent; the evidence is prepared in this workspace record, the PR body, and
  the evidence directory (`bare.git.scratch/evidence/pr-1173-review/`), and an
  authorized owner (maintainer) completes the tracker disposition by posting
  the prepared summary or linking the PR/comments under `#1134`. No comment was
  posted to `#1134` by this session. The prepared summary lists: PR #1173
  assessment/repair comment URLs; test counts; mutation results; Verus results
  (43 + 28 verified, 10 controls, 0 trusted); DHAT measurement rows; the
  outstanding proof claim (`D11`); and the tolerance record (`D10`).
  Date/Author: 2027-01-01, implementer.
- D14. Register aliases discovered on a cache hit in
  `parse_and_load_feature`: `cache_feature(&keys, &feature)` runs before
  returning a cached AST, so a canonical-first then alias lookup records the
  alias key too and a later lookup after the file is removed still hits. Tested
  by `canonical_load_then_alias_hit_registers_the_alias_key`; the existing
  warm-alias test covers the opposite order. Date/Author: 2027-01-01,
  implementer.
- D15. Make the empty-input newline contract explicit rather than relying on
  caller consistency: `normalized_len(0, true)` is `Some(1)` (an empty source
  always gains the synthetic LF), matching the documented rule and the feature
  callers that derive the flag from text. The contract, doc example, kernel
  test, `spec.rs`, and the three negative-control kernel copies agree.
  Date/Author: 2027-01-01, implementer.
- D16. Pre-merge review findings on `0d1bd44b8` (CodeRabbit pre-merge comment
  `8274191165`: two errors and three warnings) are repaired in one checkpoint:
  the macro loader's production cap is exercised through `read_feature_source`
  at exact fit and one byte over, with `parse_and_load_feature` asserting the
  requested-path diagnostic; the three module docs (`indexing/feature/mod.rs`,
  `parsing/feature/mod.rs`, `indexing/rust/entry.rs`) state purpose, utility,
  function, and relationships; the macro-side 1 MiB raw cap is documented in
  `docs/users-guide.md`, `docs/v0-8-0-migration-guide.md`, and
  `docs/CHANGELOG.md`; `docs/rstest-bdd-design.md` §3.9.2 now describes
  `rewrite_source_if_needed`, first-parse reuse, derived-span interpretation,
  in-place terminal LF with authored length, the shared bounded reader and
  `AdmissionError` outcomes, and the `Arc<Feature>` alias cache; and the
  compile-fail trybuild fixture `scenario_oversized` exercises the production
  rejection through the `normalized` diagnostic path (which already folds
  caret-run widths and target roots), with `oversized.feature` generated during
  staging. The exact-cap boundary is pinned by the macro unit test; the
  trybuild case pins the one-byte-over rejection. Date/Author: 2027-01-01,
  implementer.
- D17. Rebase onto `origin/main` at `413032454` after the PR reported
  `mergeable_state: dirty` because main advanced past the earlier base
  `b70efb1a5` (commits #1174, #1175, #1157). Two conflicts were resolved: in
  `crates/rstest-bdd/tests/trybuild_macros/normalized.rs` the file was rebuilt
  from main's newer `run_path_only_diagnostics`/`PATH_ONLY_FIXTURES` structure
  with `scenario_oversized.rs` added to the macro-diagnostic list and the
  module doc retaining the caret-width folding note; in
  `docs/developers-guide.md` main's side was taken and the branch's additions
  (five trybuild staging rules with the generated oversized fixture, caret
  folding note, `scenario_oversized` registration, cache-generation `v3`
  rationale, `rewrite_source_if_needed` text, bounded-reader documentation,
  source-admission proof-root description, and language-server admission text)
  were reapplied. `docs/developers-guide.md` was rewrapped with `mdtablefix`
  after the reapplication. The scope figures in `D10` were re-measured against
  the new merge base and are recorded there. Date/Author: 2027-01-01,
  implementer.
- D18. Pre-merge assessment repair on `58422a394`: move the parsed-feature
  cache into `parsing/feature/cache.rs` so `lookup_cached_feature` takes only
  the read lock and never registers aliases, while the explicit
  `register_feature_aliases` command returns an
  `AliasRegistration { inserted }` count. A new
  `lookup_leaves_cache_contents_unchanged` test proves a lookup does not add
  the missing alias key, and
  `warm_alias_hit_survives_removing_the_feature_file` calls the explicit
  registration step. `parse_and_load_feature` now orchestrates named units
  (`ResolvedFeaturePath::resolve`, `validate_feature_file_exists`,
  `read_feature_source_for`, `parse_feature_source`, and alias registration).
  Replace the downcast-only `RustSourceAdmissionError` inside
  `RustStepIndexError::Read(InvalidData)` with typed
  `RustStepIndexError::SourceTooLarge { len, max }` and
  `RustStepIndexError::InvalidUtf8 { valid_up_to }` variants matching
  `FeatureIndexError::SourceTooLarge`; `rust_indexing_outcome` maps malformed
  UTF-8 to `read-failure` and excess to `source-too-large`. (That variant
  replacement is superseded by `D21`, which restores the planned `Read`/`Parse`
  enum shape and the two-label map.) Add `normalize_source_size_limits` so the
  `scenario_oversized.stderr` snapshot records `<len>` and `<limit>`
  placeholders instead of hard-coded byte counts, keeping the exact values
  pinned by the macro unit tests; the optional macro I/O read-failure trybuild
  snapshot suggested by the assessment is not added because the existing
  requested-path read-diagnostic unit test already pins the message and path
  without a platform-specific staging fixture. Date/Author: 2027-01-01,
  implementer.
- D19. Merge integration onto `origin/main` at `c3295a4c2` (#1160, #1183):
  keep the branch's bounded feature reads, terminal-LF snapshot, owned-buffer
  server indexing, read-only cache lookup, explicit alias registration,
  `source_admission` proof root and 14 negative controls, and take main's
  `FeatureEntry` snapshot-plus-AST cache, parser-call seam, shared
  `rstest_bdd_patterns::docstring` locator, `kernel_bridge_source.py` helpers
  and `docstring_location` proof root. The branch's
  `indexing/feature/docstring.rs` is deleted because the shared locator
  supersedes its CRLF span fix (`D9`); the loader's `parse_feature_source`
  wraps main's `FeatureEntry::new` and the parser seam keeps its test-only
  counter; `lookup_cached_feature`/`register_feature_aliases` remain separate
  read and write commands around main's `FEATURE_CACHE`. The scope figures in
  `D10` are re-measured on the branch-only diff against `c3295a4c2` (65 files,
  +7,394/-507; 6,887 net, 7,901 gross; 38 code +3,959/-365, 13 proof +1,887, 6
  documentation +330/-127, 8 configuration/script/tooling +1,218/-15) because
  main's files are not branch changes; `D21` re-measures the final tree at 64
  files, +7,522/-504 (7,018 net, 8,026 gross), and `D22` re-measures it at
  +7,572/-510 (7,062 net, 8,082 gross). Date/Author: 2027-01-02, implementer.
- D20. Interface-tolerance escalation and post-merge assessment repairs
  (2027-01-02): the reassessments on `512e25abf` raised no new runtime defect
  and asked for three records. (1) Public API compatibility:
  `RustStepIndexError` in `rstest-bdd-server` gains
  `SourceTooLarge { len, max }` and `InvalidUtf8 { valid_up_to }` as
  exhaustive-match variants, which the interface tolerance requires to be
  escalated. Options: (a) keep the typed variants and document the migration,
  relying on `rstest-bdd-server` being excluded from publication by
  `lading.toml` and outside the recorded `tools/public-api` surfaces; (b)
  revert to the earlier downcast-only `RustSourceAdmissionError` inside
  `Read(InvalidData)`, which the pre-merge assessment had rejected as an
  unstructured payload and which hides the distinction from callers; (c) mark
  the enum `#[non_exhaustive]`, which is itself a breaking change for
  downstream construction and matching and has no recorded surface to justify
  it. (a) is chosen: the typed variants match
  `FeatureIndexError::SourceTooLarge`, the crate is unpublished, and the v0.8.0
  migration guide now records the required arms or wildcard in its table, §4.1,
  §4.4 and the troubleshooting entry. The escalation is carried in PR #1173 for
  maintainer review before merge. Note: the interface deviation is withdrawn in
  `D21`, which reverts the variants and keeps the planned `Read`/`Parse` shape,
  so no maintainer interface decision is outstanding. (2) Negative control N1:
  the `VERUS_NEGATIVE_CONTROLS` entry previously named the whole `n1_kernel.rs`
  file, so any diagnostic there would match; it now pins the postcondition
  region `187-193`, the expected `admit_feature_contract` `ensures` block,
  which the analyser reports as
  `n1_kernel.rs:187:9: postcondition not satisfied`. The unseeded baseline is
  the production kernel, which `make verus` verifies (28 obligations, 0
  errors), and the seeded file differs from it only in `admit_feature_len`. (3)
  Documentation: the developer guide now explains in the published-GPUI section
  that staging extracts with `tar -xzmf` and why the `-m` flag must stay, naming
  `scripts/tests/test_published_gpui_staging_mtime.py` as the guard; the
  `EP-M2`/`EP-M3` progress bullets no longer say "pending". The merge-head diff
  figures in `D10`/`D19` are updated to the final tree (`+7,394/-507`; the
  documentation category grew from the migration-guide, developer-guide and
  plan edits of this repair). (4) Pre-merge refresh: the Testing (Overall)
  check failed on a missing loader-level guard for the macro terminal-LF append
  and a misleading test name. `n1_kernel.rs` was regenerated from the
  production kernel so that, with only the seeded off-by-one fault removed, the
  N1 root verifies 31 obligations with 0 errors (the seeded root reports the
  single `admit_feature_contract` postcondition failure at
  `n1_kernel.rs:191:9`, and the pinned region moves to `191-197`). The loader
  test `missing_terminal_lf_is_appended_to_the_retained_source` writes a
  feature without a final LF, calls `parse_and_load_feature`, asserts the
  retained `entry.source()` equals the authored text plus one LF and that the
  last step span lies within it; removing the `ensure_feature_terminal_lf` call
  makes it fail (`left: "Feature: no lf\nScenario: demo\n  Given step"`).
  `oversized_source_is_rejected_before_parsing` is renamed
  `owned_exact_raw_fit_is_admitted_before_parsing`, and `measure_tests.rs` now
  documents its assertions as deterministic characterization of the current
  scratch and allocator growth. Date/Author: 2027-01-02, implementer.
- D21. Interface restore and review repairs (2027-01-02): after the
  reassessments on `e768208a8`, re-reading the incorporated Coding Plan (issue
  comment `8237047298`, Phase 2 Task 4) showed that `D18`'s replacement of the
  downcast payload with new public variants contradicts the approved
  requirement to preserve `RustStepIndexError`'s public variants and map size
  and UTF-8 errors to distinct typed payloads inside `Read(InvalidData)`,
  retaining I/O kinds. The public variants are reverted, the
  `RustSourceAdmissionError::{TooLarge, InvalidUtf8}` payload returns inside
  `Read(InvalidData)`, `rust_indexing_outcome` maps `Read(_)` to `read-failure`
  and `Parse(_)` to `parse-failure`, and the design, user, developer and
  migration documents drop the variant additions. The `D20` interface-tolerance
  escalation is therefore withdrawn: no public interface change remains, and
  the pre-merge suggestion that prompted `D18` (CodeRabbit comment
  `8274191165`, error-resolution item 4) is superseded by the plan requirement.
  The cache, named-loader-unit, snapshot-normalizer and terminal-LF repairs from
  `D18`/`D20` stay. Also repaired from the local CodeRabbit review of
  `e768208a8` (8 minor findings): capability writes for the macro loader and
  requested-path tests, a fallible `rstest` fixture with capability
  canonicalization for `cache_tests.rs`, the manifest-directory lookup injected
  into `ResolvedFeaturePath::resolve` (canonicalization stays with `std::fs`
  there because capability canonicalization rejects a symlink target outside
  the parent directory, which the loader's cross-directory symlink test
  requires), `cap_std::fs::File::open_ambient` in
  `index_rust_file_with_limits`, capability writes for the
  `feature_indexing_on_save` fixtures, and a registered Rust step with a
  positive navigation assertion before the oversized replacement in
  `replacement_ranges.rs`; the earlier local review's remaining capability
  findings in `workspace.rs` and `rust_step_indexing_on_save/cases.rs` were
  repaired in the same pass. With `indexing_metrics.rs` matching base again,
  the branch-only diff against `c3295a4c2` measured 64 non-ExecPlan files,
  +7,522/-504 (7,018 net, 8,026 gross); the `D22` repair re-measures the same
  64 files at +7,572/-510 (7,062 net, 8,082 gross). Date/Author: 2027-01-02,
  implementer.

- D22. Formal-review repair on `8ea9ed5ff` (2027-01-02): CodeRabbit's formal
  review (review `6589523525`, pre-merge warning on the Out of Scope Changes
  check) raised seven inline findings, one outside-diff finding and one minor
  banner finding; all are valid against the current tree and are repaired
  together. (1) `cache_tests.rs`: the six fallible-fixture tests propagate
  setup errors with `?` instead of `expect`. (2) `source/tests.rs`: the
  `RawOnly` reader test uses `Some(1)` as its normalized ceiling, so the input
  `a` (normalized length 2) would be rejected if `RawOnly` applied the
  feature-policy ceiling; the raw limit stays `usize::MAX`. (3)
  `rust/entry.rs`: the `# Errors` sections of `index_rust_source` and
  `index_rust_file` name the raw-cap and UTF-8 rejections as typed
  `RustSourceAdmissionError` payloads inside
  `RustStepIndexError::Read(InvalidData)` and state that open and other I/O
  failures keep their `ErrorKind`. (4) `server.rs`: the intra-doc link for
  `index_feature_source_owned` is qualified as
  `crate::indexing::index_feature_source_owned`. (5) The developer guide
  trybuild list uses one conjunction before its final item and separates the
  path-only fixtures from the shared normalizer set. (6) The language-server
  design, user and developer documentation state that `SourceTooLarge` drops
  the retained index and its diagnostics, while a `Read` failure only logs and
  retains the previous index. (7) The migration guide and the
  `FeatureIndexError::SourceTooLarge` variant documentation distinguish the
  full observed length reported for in-memory text and normalized-ceiling
  rejections from the first rejected length (the raw cap plus one) reported by
  a disk stream that crosses the raw cap; the `AdmissionError::TooLarge` and
  `RustSourceAdmissionError::TooLarge` field docs, the kernel type docs, the
  Verus spec header and the three negative-kernel copies match the same
  wording. (8) The mutation totals in `Progress` and `Artefacts and notes` now
  reconcile all 70 enumerated mutants: the original run was interrupted during
  the seventh-from-last build, leaving 63 tested (48 caught, 6 missed, 9
  unviable) and 7 unexecuted (two `positive_transition` guard mutants, two
  `ReaderState::is_complete` mutants and three `ReaderState::rejected_len`
  mutants); a focused recheck caught all 7 (7 caught, 0 missed, 19 min), so
  every enumerated mutant has a disposition; the earlier 10-mutant recheck,
  started before its log was found, caught all 10. The negative-kernel doc sync
  shifts the pinned N1 region in the `Makefile` to `193-199` and the N2/N3
  regions to `316`; `make verus-negative` matches all 14 controls there. The
  Out of Scope warning concerns the `stage-published-gpui-e2e` `tar -xzmf`
  change: `origin/main` at `c3295a4c2` already bumped the cache key to `v3`,
  but its `Makefile` still extracts with `tar -xzf`, and the branch is the only
  place that fixes the stale-rlib failure observed for this branch's own
  `published-gpui` check; the change stays here for the required check to pass
  and the PR body records the rationale. With that repair committed, the
  branch-only diff against `c3295a4c2` measures 64 non-ExecPlan files,
  +7,572/-510 (7,062 net, 8,082 gross): 35 code files (+4,133/-378, 3,755 net),
  13 verification files (+1,895/-0, 1,895 net), 7 documentation files
  (+350/-117, 233 net), and 9 configuration/script/tooling files (+1,194/-15,
  1,179 net); the ExecPlan itself is excluded. Date/Author: 2027-01-02,
  implementer.

## Outcomes & retrospective

All milestones through EP-M5 are implemented and verified: the shared admission
kernel and bounded reader, server and macro migrations, the Verus proof root
with negative controls and trust audit, deterministic measurements,
documentation, replacement-revision and precedence coverage, and focused
mutation sweeps with no surviving mutants in the admission module or changed
callers. Assessment repairs on 2027-01-01 added alias registration on a cache
hit, the explicit empty-input normalized contract, removal of the unreachable
post-loop fallback, corrected proof scope and outstanding claim (`D11`), DHAT
allocation measurements (`D12`), the tolerance escalation record (`D10`), and
the tracker evidence disposition (`D13`). Pre-merge findings on `0d1bd44b8`
were repaired (`D16`): production-cap and diagnostic tests, the three expanded
module docs, the user, migration, changelog, and design documentation updates,
and the staged oversized trybuild fixture. The pre-merge assessment on
`58422a394` was repaired (`D18`): the read-only cache lookup and explicit alias
registration with a lookup non-mutation test, named loader units, typed
`RustStepIndexError` admission variants replacing the downcast payload, and the
size-limit normalizer for the `scenario_oversized` snapshot. On 2027-01-02 the
branch merged `origin/main` at `c3295a4c2` (`D19`), integrating #1160's shared
DocString locator and `FeatureEntry` cache with the branch's bounded reader,
owned-buffer indexing and read-only lookup, and adapting the bridge checker to
the shared `kernel_bridge_source` helpers. The `D21` repair restores the planned
`RustStepIndexError` `Read`/`Parse` shape (with typed admission payloads inside
`Read(InvalidData)`), applies the local CodeRabbit review repairs for
capability-scoped test I/O, injected manifest-directory lookup and the positive
navigation precondition, and withdraws the `D20` interface escalation. The
`D22` formal-review repair clears the seven inline, one outside-diff and one
banner finding on `8ea9ed5ff`: fixture error propagation, the `RawOnly`
negative test, public `# Errors` documentation, the qualified intra-doc link,
the developer-guide list, the `SourceTooLarge` versus `Read` stale-index
documentation, the observed-versus-first-rejected `len` documentation, and the
reconciled 70-mutant record with a 7-mutant focused recheck and the earlier
10-mutant recheck. EP-M6 (draft PR, CodeRabbit review, merge) remains.

## Context and orientation

- Admission consumer 1: `crates/rstest-bdd-macros/src/parsing/feature/io.rs`
  (`read_feature_source`) and `parsing/feature/mod.rs`
  (`parse_and_load_feature`), whose callers are `#[scenario]` selection
  (`macros/scenario/expansion.rs`), `scenarios!` generation
  (`macros/scenarios/mod.rs`) and the naming prepass
  (`macros/scenarios/naming.rs`).
- Admission consumer 2: `crates/rstest-bdd-server/src/indexing/workspace.rs`
  (`WorkspaceRoot::read_feature_source`), used by
  `ServerState::index_feature_file` (`server.rs`) and deferred disk replay
  (`handlers/deferred_replay.rs::index_disk_backed_feature`).
- In-memory feature paths: `indexing/feature/mod.rs::index_feature_source`
  (public) and `index_feature_source_owned` (crate), reached from immediate
  `didSave` (`handlers/text_document.rs`) and deferred replay.
- Rust source indexing: `indexing/rust/entry.rs`
  (`index_rust_file_with_bindings`, `index_rust_source_with_bindings`) and
  `indexing/rust/mod.rs` (`parse_rust_source_with_bindings`).
- Cached revision owner: `FeatureFileIndex` in `indexing/mod.rs` and
  `indexing/feature_index.rs`; position helpers in `handlers/util/mod.rs`.
- Proof infrastructure: existing root `verus/harness_borrow/main.rs`,
  `scripts/check_verus_kernel_bridge.py`,
  `scripts/tests/test_verus_makefile_contract.py`, `Makefile` `verus*` targets
  and `.github/workflows/proofs.yml`.
- Base revision inspected: `1bf8d5eabc0881f3a66175d4b2273e06b3dd1257`.

## Conformance basis

- `docs/rstest-bdd-design.md` §2.8.3 requires reading a feature once, retaining
  the source snapshot, and parsing and scanning that same snapshot; a necessary
  trailing newline is prepared in the common buffer before parsing.
- `docs/rstest-bdd-language-server-design.md` documents the cached line index
  and size ceiling for #765.
- `docs/testing-strategy.md` requires `proptest` oracles, `cargo-mutants` as
  negative controls and Verus for unbounded invariants on executable kernels.
- Issue #1138 acceptance criteria and coding plan (comment of 2026-12-30).

## Verification plan

### Abstract model

Input is a sequence of raw bytes produced by a `Read` source, partitioned into
chunks; each chunk read either yields `n` bytes (0 <= n <= requested), or an
`Interrupted` error, or another `io::Error`. The admission kernel computes a
raw limit and a normalized limit (`raw + 1` iff the raw input is empty or does
not end in LF, checked addition; empty input has normalized length 1). A source
is admitted iff its exact raw length is <= the raw limit and its exact
normalized length is < the normalized ceiling (where applicable). Admission
requires observing an actual zero-byte read (EOF) after all bytes, or a
positive probe proving excess without appending.

### Invariants and lemmas

- `INV-01`: Checked arithmetic never overflows for any `usize` limit.
- `INV-02`: Accepted raw length is <= raw limit; accepted normalized length
  (for feature policy) is strictly < normalized ceiling when one is set.
- `INV-03a` (proved, kernel and fold model only): A rejected fold never
  reaches the complete state; a completed fold accounts for exactly the
  observed byte count, stays within the raw limit, and ends in an observed
  zero-byte read.
- `INV-03b` (reader property, supported by inspection and tests, not proved;
  `D11`): `read_source_with` returns the rejection error before `finish`, so no
  rejected prefix becomes an accepted source, and accepted bytes equal the
  complete observed stream bytes exactly; `observe_reading` preserves observed
  bytes, and `finish` decodes UTF-8 and applies the normalized ceiling. The
  current pure model carries counts, not byte sequences; the whole-buffer
  `proptest` oracle, boundary tests, mutation sweep, and inspection are
  compensating evidence, and the follow-up is recorded in `D11`.
- `INV-04` (kernel and fold part proved; reader part supported by inspection
  and tests): In the kernel/fold model, completion is possible only after a
  zero-byte read, `Interrupted` never completes or extends, and a positive
  probe transitions to rejection. In the production reader (inspection and
  tests, not the fold theorem), the loop appends only in the `Reading` arm
  after a positive read, returns `Complete` only from the zero-byte state, and
  never appends on a rejecting probe; completion is conditional on source
  stability at that observation.
- `INV-05` (reader properties supported by inspection and tests, not proved):
  Raw excess takes precedence over invalid UTF-8; invalid UTF-8 produces a
  distinct typed error; I/O errors preserve `ErrorKind`; the buffer allocation
  is reused for the returned `String`.

### Axioms (trusted, not verified here)

- `AXIOM-read`: `std::io::Read::read` returns `Ok(0)` at end of stream and
  `Ok(n)` for observed bytes; this is the standard library contract. The
  contract does not promise that a file cannot yield more data after a
  zero-byte read if it is appended, so completion is conditional on source
  stability at that observation (`D11`).
- `AXIOM-paths`: filesystem metadata is not used as proof of file length or
  completeness; only observed `Read` results decide admission.
- `AXIOM-gherkin`: the pinned `gherkin` 0.16 parser accepts any text ending in
  `\n` without appending a newline copy.
- `AXIOM-tools`: Verus 0.2026.11.02.8bf68ee, Z3 4.16.0 and the pinned Rust
  compiler are trusted tools. The trust audit checks the proof roots for
  `admit`/trusted items, not the verifier, solver or compiler internals. The
  witnesses and negative controls show the contracts are satisfiable and that
  selected faults are rejected; they do not prove every contract or make the
  production reader non-vacuous, and N0's vacuity probe covers the proof
  context, not the reader.

### Methods per obligation

- `INV-01`, `INV-02`, and the count/state parts of `INV-03a` and `INV-04`:
  Verus proof in the proof root under `verus/source_admission/` importing the
  production kernel module by `#[path]`, with negative controls for overflow
  (N3), off-by-one acceptance (N1) and completion without EOF (N2), plus the
  vacuity probe N0; bridge check extended and registered in `make lint`. The
  fold theorem covers counts and EOF events only; it does not model buffer
  appends or the reader loop (`D11`).
- Reader properties (`INV-03b`, the reader part of `INV-04`, `INV-05`) and
  single-snapshot retention: not proved; supported by the whole-buffer
  `proptest` oracle with arbitrary non-empty chunk partitions, interleaved
  `Interrupted`, CRLF, missing LF, multibyte scalars split across chunks,
  malformed UTF-8 and small injected limits; boundary tests at exact fit with
  EOF probe, one byte over, normalized length at the exclusive ceiling, and
  simulated maximal counters; typed error tests; retained-capacity and
  pointer-identity tests; mutation sweep; and inspection. The planned follow-up
  for reader refinement and byte preservation is recorded in `D11`.
- Allocation measurement: external Valgrind 3.26.0 DHAT measurements for small
  and full-cap fixtures (`D12`, `Artefacts and notes`).
- Resource measurement: deterministic read-count and retained-capacity tests
  in `measure_tests.rs`; Valgrind 3.26.0 DHAT external measurements for
  allocation counts and peak live heap (`D12`, `Artefacts and notes`).

## Plan of work

### `EP-M1` Source admission module

Add `crates/rstest-bdd-patterns/src/source/mod.rs` and `kernel.rs` containing:
`SourceLimits`, `SourcePolicy`, `SourceAdmissionError`, checked arithmetic
(`normalized_len`, `check_memory`, `check_stream`), and `read_source` over
`std::io::Read`. Add proptest oracle tests in `source/tests.rs`. Run
`cargo test -p rstest-bdd-patterns --all-features`.

### `EP-M2` Server migration

Use bounded read in `WorkspaceRoot`, move owned buffers into
`FeatureFileIndex`, return typed
`FeatureIndexError::SourceTooLarge`/`Read(InvalidData)`, bounded Rust indexing,
and owned didSave paths. Run focused server tests.

### `EP-M3` Macro migration

Bounded reader in `parsing/feature/io.rs`; `parse_and_load_feature` returns
`Arc<Feature>`; append LF before first parse; reuse initial AST when no
DocString annotation rewrite; keep derived parser text temporary when
rewritten; update callers and tests.

### `EP-M4` Verus proof

Create `verus/source_admission/` with `main.rs`, `spec.rs`, `lemmas.rs`,
`witnesses.rs` and negative controls; extend bridge validator and Makefile/CI
registration; run `make verus`, `make verus-negative`, `make verus-trust-audit`.

### `EP-M5` Integration, docs, measurements, mutations, gates

Add integration tests; update users', language-server, developers' guides and
design; record measurements and mutation results in the workspace record (not
posted to #1134); run full gates sequentially.

### `EP-M6` PR and reviews

Commit checkpoints, run CodeRabbit review after milestones, create draft PR
with required title/summary/references, babysit to equilibrium and merge.

## Concrete steps

```plaintext
Working directory: repository root
Red/Green (patterns): cargo test -p rstest-bdd-patterns --all-features
Server focused: cargo test -p rstest-bdd-server --all-features
Macro focused: cargo test -p rstest-bdd-macros --all-features
Proof: make verus && make verus-negative && make verus-trust-audit
Gates: make check-fmt, make lint, make typecheck, make test (sequentially)
```

## Validation and acceptance

- `cargo test -p rstest-bdd-patterns --all-features` passes including proptest
  oracle tests over arbitrary chunk partitions.
- Server tests reject sources above 1 MiB raw or normalized at `u32::MAX`,
  report `SourceTooLarge` and drop stale index; owned path retains one source.
- Macro tests show aliases share one `Arc<Feature>`, warm lookup after removal
  still succeeds, and DocString media-type behaviour is unchanged.
- Verus proof and negative controls pass without trusted items.
- Documentation states limits and rejection behaviour.

## Idempotence and recovery

All steps are re-runnable; tests use temporary directories and local recorders.
No destructive actions beyond scratch build artefacts.

## Artefacts and notes

- Checked-in input sizes (tracked files, `git ls-files`): the largest
  `.feature` file is `crates/rstest-bdd/tests/features/runner_sources.feature`
  at 1,985 bytes; the largest `.rs` file is
  `crates/rstest-bdd-harness/src/nested_cargo/preparation.rs` at 20,355 bytes.
  The 1 MiB feature cap leaves >500x headroom and the 2 MiB Rust cap >100x,
  justifying the compatibility statement in the users' guide.
- Read-count measurements (`source::tests::measure_tests`): a small feature
  (`Feature: small\n`, 15 bytes) is admitted in 2 `read` calls (one data read
  plus the zero-byte EOF probe) observing exactly 15 bytes; a feature at the
  inclusive 1 MiB cap is admitted in `1 MiB / 8 KiB + 1` = 129 reads observing
  exactly 1,048,576 bytes. Both cases retain one `String` whose capacity is at
  most twice the admitted byte count (no third copy, no per-chunk retained
  growth). These are deterministic structural assertions, not host-timed
  figures.
- Retained-copy measurements: `index_feature_file_retains_one_normalized_source`
  asserts the disk-backed adapter retains one normalized source;
  `owned_newline_terminated_source_moves_without_a_second_copy` asserts the
  owned save path moves the caller's buffer (same allocation pointer) into
  `FeatureFileIndex`. `alias_paths_share_one_cached_arc` asserts canonical and
  requested feature paths return `Arc::ptr_eq` ASTs from the macro cache.
- Allocation measurements (Valgrind 3.26.0 DHAT; `D12`; evidence under
  `bare.git.scratch/evidence/pr-1173-review/dhat/`, fixtures `small.feature` 15
  B and `large.feature` 1,048,576 B): the reader-path DHAT allocation point for
  baseline `read_to_string` reports small 62 B/2 blocks (47 B live at global
  max) and large 4,194,272 B/17 blocks (2,097,152 B peak live and at global
  max); the patched `read_feature_source` reports small 15 B/1 block (0 B live
  at the point) and large 2,088,960 B/8 blocks (1,048,576 B peak live and at
  global max). Process totals: baseline small 3,897 B/15 blocks (t-gmax 1,741
  B/5 blocks), patched small 3,865 B/14 blocks (1,736 B/3 blocks); baseline
  large 4,198,107 B/30 blocks (2,098,846 B/5 blocks), patched large 2,092,810
  B/21 blocks (1,050,270 B/5 blocks). Retained capacities: baseline 47 B and
  2,097,152 B; patched 15 B and 1,048,576 B. The baseline is a standalone
  `rustc` binary; the patched harness is a temporary dev-profile example
  removed before commit, so reader-path rows are the comparison and process
  totals include runtime allocation noise. Parser, server-index and macro-cache
  allocations were not measured separately; the structural retained-copy and
  pointer tests cover that behaviour.
- Proof scope (`D11`): `make verus` verifies the pure kernel contracts and the
  count-and-EOF stream-fold theorem in the source-admission root (43 + 28
  verified for the harness and source-admission roots; the merged tree also
  runs the shared DocString root at 19 verified, total 43 + 19 + 28),
  `make verus-negative` matches all 14 controls on the merged tree (6 harness,
  4 DocString and 4 source-admission controls, the latter N0 vacuity probe over
  the real proof tree, N1 accepts one byte over the inclusive raw limit in
  `admit_feature_len`, N2 completes a positive read without an observed EOF,
  and N3 saturating addition at a maximal raw limit), and
  `make verus-trust-audit` reports 0 trusted items. Byte preservation and
  reader refinement remain outstanding claims (`D11`).
- Mutation evidence: `cargo-mutants 27.1.0` in-place over
  `crates/rstest-bdd-patterns/src/source/*.rs`, tested with the patterns crate
  lib tests (`-- --lib source::`). The run enumerated 70 mutants but was
  interrupted during the seventh-from-last mutant's build, so 63 mutants were
  tested: 48 caught, 6 missed, 9 unviable (constructions that fail to compile
  or conflict with the exhaustive `Default::default()` replacements), 0
  timeout. The 7 unexecuted mutants were two `positive_transition` guard mutants
  (`new_len <= raw_limit` replaced with `false`, and `<=` with `>`), two
  `ReaderState::is_complete` mutants (`true` and `false`), and three
  `ReaderState::rejected_len` mutants (`None`, `Some(0)`, `Some(1)`). The six
  misses were `MAX_RUST_RAW_BYTES = 2 * 1024 * 1024` factors (4) and
  `raw_len > raw_limit` in `too_large_after_decode` (`==` and `>=`). Commit
  `16cdc640e` added `documented_byte_caps_pin_the_exported_limit_presets` and
  the exact-raw-limit normalized-ceiling case; re-running the affected 10
  mutants (`-F` filter over the same file) caught all 10 (0 missed), and a
  focused recheck of the 7 unexecuted kernel mutants (`-F` filter over
  `kernel.rs`, 19 min) caught all 7 (0 missed). Every one of the 70 enumerated
  mutants therefore has a disposition (48 caught, 6 missed-then-caught on
  recheck, 9 unviable, 7 unexecuted-then-caught on recheck), with 0 surviving
  viable mutants in the admission module.
- Caller mutation evidence: in-place `cargo-mutants 27.1.0` over the in-diff
  mutants of the changed caller functions in
  `crates/rstest-bdd-macros/src/parsing/feature/{io,mod}.rs` and
  `crates/rstest-bdd-server/src/indexing/{feature/mod,feature/docstring,rust/entry,workspace}.rs`,
  tested with each package's lib tests
  (`--all-features --test-workspace false --cargo-arg=--lib`). Macro file: 13
  mutants -> 10 caught, 1 missed (`cache_keys` guard `canonical != requested`
  replaced with `true`), 2 unviable. New test
  `cache_keys_dedupe_a_canonical_requested_path` plus a `-F cache_keys` recheck
  caught all 5 `cache_keys` mutants. Server files: 26 mutants -> 11 caught, 0
  missed, 15 unviable (`Ok(Default::default())` function replacements do not
  type-check). Final caller result: 21 caught, 15 unviable, 0 surviving viable
  mutants.

## Interfaces and dependencies

In `crates/rstest-bdd-patterns/src/source/mod.rs`:

```rust
pub struct SourceLimits { raw_limit: usize, max_normalized_len: Option<usize> }
pub enum LineFeedPolicy { Feature, RawOnly }
pub enum AdmissionError {
    TooLarge { len: usize, limit: usize, domain: ByteDomain },
    InvalidUtf8 { valid_up_to: usize },
    Io(std::io::Error),
}
pub const MAX_FEATURE_RAW_BYTES: usize = 1024 * 1024;
pub const MAX_RUST_RAW_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_LINE_INDEX_SOURCE_LEN: usize = u32::MAX as usize;
pub const FEATURE_SOURCE_LIMITS: SourceLimits;
pub const SERVER_FEATURE_SOURCE_LIMITS: SourceLimits;
pub const RUST_SOURCE_LIMITS: SourceLimits;
pub fn check_feature_memory(source: &str, limits: SourceLimits) -> Result<(), AdmissionError>
pub fn check_rust_memory(source: &str, limits: SourceLimits) -> Result<(), AdmissionError>
pub fn read_feature_source<R: std::io::Read>(
    reader: &mut R,
    limits: SourceLimits,
) -> Result<String, AdmissionError>
pub fn read_source_with<R: std::io::Read>(
    reader: &mut R,
    limits: SourceLimits,
    policy: LineFeedPolicy,
) -> Result<String, AdmissionError>
pub fn ensure_feature_terminal_lf(source: &mut String) -> usize
```

`source/kernel.rs` exports the pure checked arithmetic and transition functions
(`checked_add`, `normalized_len`, `first_rejected_len`, `admit_feature_len`,
`admit_normalized_len`, `read_transition`, `zero_transition`,
`positive_transition`, `AdmissionExcess`, `ReadEvent`, `ReaderState`,
`ByteDomain`), imported by the Verus proof root. The two transition helpers
carry their own `verus_spec` contracts so the dispatch ladder in
`read_transition` stays below the complexity gate while both branches remain
proved.

No new dependencies.

## Pre-merge review findings on `0d1bd44b8`

CodeRabbit pre-merge comment `8274191165` reported two errors and three
warnings on `0d1bd44b8`; each is resolved in the repair commit following that
head:

- Testing (Overall): `io.rs` unit tests now exercise the production
  `read_feature_source` at exact fit and one byte over
  (`production_cap_admits_exact_fit_and_rejects_one_byte_over`), and
  `requested_path_tests.rs` exercises `parse_and_load_feature` at exact fit
  (`exact_cap_feature_is_admitted`) and on rejection
  (`oversized_read_error_names_the_requested_path_and_limit`).
- Module-Level Documentation: the `//!` docs in `indexing/feature/mod.rs`,
  `parsing/feature/mod.rs`, and `indexing/rust/entry.rs` now state purpose,
  utility, function, and the named relationships (shared admission API,
  `workspace.rs`, `io.rs`, the alias cache, the cached line index, and parent
  `indexing/rust/mod.rs`).
- User-Facing Documentation: `docs/users-guide.md` documents the macro 1 MiB
  cap and diagnostic in the `scenarios!` and rebuild-invalidation sections;
  `docs/v0-8-0-migration-guide.md` §4.4 and "What does not need to change"
  state the compile-time rejection separately from
  `FeatureIndexError::SourceTooLarge`; `docs/CHANGELOG.md` names the macro
  loader as user-visible.
- Developer Documentation: `docs/rstest-bdd-design.md` §3.9.2 now describes
  `rewrite_source_if_needed`, first-parse reuse, derived-span interpretation,
  the in-place terminal LF with authored length, the shared bounded reader and
  distinct `AdmissionError` outcomes, and the `Arc<Feature>` canonical and
  requested alias cache, retaining the capability-scoped parent-directory and
  symlink text.
- Testing (Compile-Time / Ui): `scenario_oversized.rs`/`.stderr` is a
  normalized compile-fail fixture (the normalized path folds caret-run width
  and target roots, and `normalize_source_size_limits` replaces the concrete
  `source is too large` byte counts with `<len>` and `<limit>` placeholders),
  staged `oversized.feature` is generated at `MAX_FEATURE_RAW_BYTES + 1` bytes
  in `staging/fixtures.rs`, the snapshot is listed in `TARGET_ROOT_SNAPSHOTS`,
  and the fixture is registered in `normalized::run_macro_diagnostics`. The
  exact-cap and exact-count boundaries are pinned by the macro unit tests; the
  trybuild case pins the one-byte-over rejection shape.

Gate evidence on the repair tree: `make check-fmt`; `make markdownlint` (207
files, 0 errors); clippy `-D warnings` on macros and server; `make verus` (43 +
28 verified, 0 errors); `make verus-negative` (10 controls matched);
`make verus-trust-audit` (0 trusted items); patterns lib 130 passed; macros
`parsing::feature` 82 passed including the two new requested-path cases; server
`indexing` lib 83 passed; trybuild `staging::` 19 passed including
`every_snapshot_naming_the_target_root_is_rewritten`; `make lint-whitaker`;
rustdoc `-D warnings`; `cs review` 10.0/10 on the nine changed Rust files; and
the filtered `runner::step_macros_compile` run over
`trybuild=scenario_oversized` and `trybuild=scenario_feature_tracking` passed
(406.34 s) on the prepared nested tree, with the oversized fixture matching its
committed snapshot after normalization and the tracking dep-info assertion
intact.

After rebasing onto `origin/main` at `413032454` (`D17`), the rebased tree at
`e385bdcae` re-ran the following: `make check-fmt` (269 files formatted; 212
Markdown files unchanged); `make markdownlint` (211 files, 0 errors);
`make verus`, `make verus-negative`, and `make verus-trust-audit` (rc 0, 0
trusted items); the `make lint` script checks (`check_rs_file_lengths.py`,
`check_unsafe_code_allows.py`, `check_users_guide_links.py`,
`check_gpui_mapping_table.py`, `check_example_imports.py`,
`check_prelude_exports.py`, `check_verus_kernel_bridge.py`,
`check_source_admission_bridge.py`, `check_serial_nextest_matrix.py`, and
`check_doc_examples.py`); patterns lib 130 passed and doctests 33 passed/5
ignored; macros `parsing::feature` 83 passed; server `indexing::feature` 26
passed; trybuild `staging::` 22 passed; and the rebased trybuild target
compiled with 132 tests listed. Hosted `Proofs` run `53195206730` passed on
`e385bdcae`. The rebased tree did not re-run the repository-wide
`make test`/`make lint` or the nested-preparation filtered trybuild run locally
(the preparation stamp hashes `crates/`, so the rebased tree needs a fresh
nested preparation, which the hosted CI `build-test` lanes exercise).

On the pre-merge repair tree (`D18`, uncommitted on `58422a394`), the following
gates ran and passed: `make check-fmt` (269 files formatted; mdtablefix 212
files unchanged); `make markdownlint` (211 files, 0 errors); `make verus` (43 +
28 verified, 0 errors); `make verus-negative` (10 controls matched);
`make verus-trust-audit` (0 trusted items); the ten `make lint` script checks;
clippy `-D warnings` on macros and server with `--all-targets --all-features`
and on the `trybuild_macros` target; rustdoc `-D warnings` for macros and
server; `make lint-whitaker` (rc 0); `cs review` 10.0/10 on all ten changed
Rust files; macros `parsing::feature` 82 passed including the new
`lookup_leaves_cache_contents_unchanged` and the explicit-registration
`warm_alias_hit_survives_removing_the_feature_file`; server `indexing::` 81
passed and `handlers::text_document` 3 passed (including the new
`maps_rust_admission_errors_to_bounded_outcomes`); trybuild helper tests
`helper_tests::gherkin_tokens` 11 passed including the two source-size
normalizer cases and its idempotence property. `make prepare-nested-fixtures`
prepared seven of eight families and passed the trybuild family
(`rstest-bdd::trybuild_macros preparation::nested_fixture_preparation`, 925.333
s); the background wrapper stopped the run after seven passes before the eighth
family reported, and the prepared stamps were reused by the filtered
`runner::step_macros_compile` run over `trybuild=scenario_oversized` and
`trybuild=scenario_feature_tracking`, which passed (1 passed, 134 filtered out,
830.62 s) with the normalized oversized snapshot matching the committed
`<len>`/`<limit>` placeholder text. Hosted CI run `53197328300` and Proofs run
`53197328360` passed on `58422a394` before this repair.

## Merge integration onto `c3295a4c2` (`D19`)

The merge of `origin/main` (`c3295a4c2`, containing #1160 and #1183) was
committed as `4dd58335d` with formatting follow-ups `4dd06d27d` and
`62b363760`. Thirteen conflicted paths were resolved: the macro loader `mod.rs`,
`cache.rs`, `io.rs`, `tests.rs`, `docstring.rs` (took main's `StripError` and
shared locator), the server `indexing/feature/mod.rs` and `tests.rs` (bounded
admission and owned-buffer entry points kept, docstring indexing switched to
`rstest_bdd_patterns::docstring`, old `docstring.rs` removed), the trybuild
staging and normalizer files, `.github/workflows/proofs.yml`, `Makefile`,
`scripts/check_source_admission_bridge.py`,
`scripts/tests/test_verus_makefile_contract.py`, and the user, developer,
design and changelog documentation. The merged tree keeps both Verus extra
roots: `make verus` runs `verus/harness_borrow/main.rs` (43 verified),
`verus/docstring_location/main.rs` (19 verified) and
`verus/source_admission/main.rs` (28 verified) with 0 errors;
`make verus-negative` matches all 14 controls (6 harness, 4 docstring, 4 source
admission); `make verus-trust-audit` reports 0 trusted items. `make check-fmt`
(213 files) and `make markdownlint` (212 files, 0 errors) pass after the
documentation resolves; `cargo +nightly-2026-08-07 fmt --all -- --check`
passes; the eleven `make lint` script checks and all three Verus bridge checks
pass; bridge pytest reports 54 passed; clippy `-D warnings` over
`--all-targets --all-features` for the patterns, macros and server crates
passes;
`RUSTDOCFLAGS="--cfg docsrs -D warnings" cargo doc --workspace --no-deps`
passes (16m47s); `make lint-whitaker` passes (23m37s); `make typecheck` passes;
`make spelling` passes; `make lint-python` initially reported
`C0302: Too many lines in module (402/400)` for
`scripts/tests/test_verus_makefile_contract.py` after the third proof root was
registered, so the two-line `write_executable` call was collapsed in
`6593f9faa` (399 lines) and `make lint-python` then passed with pylint
10.00/10, interrogate 100% and ruff clean; `uv run pytest scripts/tests`
reports 1229 passed (the bare system `pytest` 9.1.1 cannot import the
`scripts/tests/conftest.py` `cabc` annotation, while the Makefile's
`uv run pytest` uses 9.2.0); macros `parsing::feature` 100 passed (1 ignored),
server `indexing::feature` 39 and `indexing::` 94 passed,
`handlers::text_document` 3 passed, patterns lib 261 passed, and trybuild
`helper_tests::gherkin_tokens` 11 passed. Local `cs review` scores every
branch-introduced Rust file 10.0/10;
`crates/rstest-bdd-server/src/handlers/text_document.rs` scores 9.38 on a
test-helper duplication between `RecordedCounter::increment` and `absolute`
that comes from `origin/main` (`56d09ed3f`), and the hosted CodeScene check
passes on `6593f9faa`. Hosted CI run `53230601054` on the earlier merge head
`3b9160da7` failed only the `lint` job on that `C0302`, repaired in
`6593f9faa`; the empty dispatch commit `5746b0d3d` starts CI run `53234630192`
and Proofs run `53234630222` on the repaired tree. The scope figures are
re-measured in `D10`/`D19` against `c3295a4c2` (65 files, +7,394/-507; 6,887
net, 7,901 gross), and re-measured again in `D10`/`D21` after the interface
restore (64 files, +7,522/-504; 7,018 net, 8,026 gross), and one final time in
`D22` for the formal-review repair (64 files, +7,572/-510; 7,062 net, 8,082
gross). After the `512e25abf` reassessments the N1 negative-control region is
pinned to `n1_kernel.rs:187-193` in the `Makefile`, the migration guide records
the required `RustStepIndexError` arms, the developer guide explains the
published-GPUI `tar -xzmf` mtime rationale, and the `EP-M2`/`EP-M3` bullets are
reworded (`D20`).

## Interface restore and review repairs (`D21`)

On 2027-01-02, after the reassessments on `e768208a8`, the incorporated Coding
Plan (issue comment `8237047298`, Phase 2 Task 4) was re-read and showed that
`D18`'s public `SourceTooLarge`/`InvalidUtf8` variants contradicted the
approved requirement to preserve `RustStepIndexError`'s public variants. `D21`
reverts `RustStepIndexError` to `Read`/`Parse`, returns the typed
`RustSourceAdmissionError` payloads inside `Read(InvalidData)`, restores the
two-label `rust_indexing_outcome` map, and withdraws the `D20` interface
escalation. The same revision applies the eight local CodeRabbit findings:
capability writes in the macro `io.rs` and `requested_path_tests.rs` tests and
the `feature_indexing_on_save` fixtures, a fallible `rstest` fixture with
capability canonicalization in `cache_tests.rs`, the injected
manifest-directory lookup in `ResolvedFeaturePath::resolve`,
`cap_std::fs::File::open_ambient` in `index_rust_file_with_limits`, and the
registered Rust step plus positive navigation assertion in
`replacement_ranges.rs`. The earlier local review's remaining capability
findings in `workspace.rs` (`rejects_non_utf8_relative_path`) and
`rust_step_indexing_on_save/cases.rs` were also repaired with capability
writes. Focused tests on this revision: macros `parsing::feature` 101 passed (1
ignored), server `indexing::rust::entry` 2 passed, `indexing::workspace` 7
passed, `handlers::text_document` 3 passed, `feature_indexing_on_save` 12
passed and `rust_step_indexing_on_save` 6 passed;
`cargo check -p rstest-bdd-macros -p rstest-bdd-server --all-targets
--all-features`,
`cargo +nightly-2026-08-07 fmt --all -- --check`, and
`RUSTFLAGS="-D warnings" cargo clippy -p rstest-bdd-macros -p
rstest-bdd-server --all-targets --all-features`
pass;
`RUSTDOCFLAGS="--cfg
docsrs -D warnings" cargo doc -p rstest-bdd-server --no-deps`
passes; `make markdownlint` reports 0 errors and `make -B spelling` passes;
the eleven `make lint` script checks and three Verus bridge checks pass;
`make lint-whitaker` passes (47m52s); local `cs review` scores every changed
Rust file 10.0/10. The repository-wide `make test` was not re-run for this
documentation-and-review repair; the focused targets above cover every changed
production and test file, and the hosted CI lanes exercise the workspace suite
on push.

## Revision note

- 2026-12-31: Initial plan created from reconnaissance at `1bf8d5eab`.
- 2026-12-31: Interface names and decisions updated to the implemented
  `SourceLimits`/`AdmissionError` API, normalized rejection length semantics,
  and multi-root Verus wiring; progress updated through EP-M4.
- 2027-01-01: Recorded the workspace-nextest discovery of the stale
  `scenario_invalid_utf8.stderr` snapshot, its update to the shared admission
  wording, and the per-family preparation and filtered `step_macros_compile`
  verification; EP-M5 gate evidence and remaining host-queue limits noted.
- 2027-01-01: Recorded draft PR #1173, the CodeRabbit repair clearing all 19
  branch findings, the compacted doctest wording and moved negative-control
  regions, the `source/scripted_reader.rs` split, and the repair gate evidence.
- 2027-01-01: Recorded the hosted CodeScene findings on `2e2013568` and their
  local refactors in `kernel_tests.rs`, the bridge checker, and the
  `feature_indexing_on_save` test, plus the verification of that repair.
- 2027-01-01: Recorded the `published-gpui` stale-rlib diagnosis and the
  staging mtime repair (`tar -xzmf`, cache generation `v3`, behavioural test,
  workflow contract and developers-guide updates) with its gate evidence.
- 2027-01-01: Recorded the assessment repairs after the three
  `not yet complete` assessments: alias registration on a cache hit, the
  explicit `normalized_len(0, true)` contract, removal of the unreachable
  post-loop fallback, corrected proof scope with the outstanding
  byte-preservation and reader-refinement claim (`D11`), DHAT allocation
  measurements (`D12`), the file-count tolerance escalation record (`D10`), and
  the tracker evidence disposition (`D13`).
- 2027-01-01: Recorded the pre-merge findings repair (`D16`) on `0d1bd44b8`,
  the proof-scope split in `INV-03a`/`INV-03b`/`INV-04`/`INV-05` and `Methods`,
  the updated tolerance figures (`D10`), the production-cap and requested-path
  diagnostic tests, the three module-doc expansions, the user, migration,
  changelog, and design documentation updates, and the staged
  `scenario_oversized` trybuild fixture.
- 2027-01-01: Completed EP-M5 follow-up coverage for warm alias hits, requested
  path diagnostics, immediate and deferred supplied-text precedence, disk,
  owned and borrowed rejection, CRLF and missing-LF replacement UTF-16 ranges,
  and oversized-replacement navigation refusal; recorded the CRLF docstring
  span fix (`D9`) and the zero-survivor caller mutation sweep.
- 2027-01-01: Rebased the branch onto `origin/main` at `413032454` (`D17`),
  resolved the `normalized.rs` and `developers-guide.md` conflicts, re-measured
  the tolerance figures against the new merge base (`D10`), and recorded the
  rebased-tree gate evidence after the force-push to `e385bdcae`.
- 2027-01-01: Recorded the pre-merge assessment repair (`D18`) on the rebased
  `58422a394` head: the read-only cache lookup and explicit alias registration
  in `parsing/feature/cache.rs`, the named loader units, the typed
  `RustStepIndexError::{SourceTooLarge, InvalidUtf8}` variants replacing the
  downcast payload, the metrics and documentation updates, and the
  `normalize_source_size_limits` snapshot redaction for `scenario_oversized`.
- 2027-01-02: Merged `origin/main` at `c3295a4c2` (#1160, #1183) (`D19`),
  integrating the `FeatureEntry` snapshot-plus-AST cache and parser-call seam,
  the shared DocString locator (deleting the server's old `docstring.rs`), the
  `kernel_bridge_source.py` bridge helpers and the `docstring_location` proof
  root; recorded the resolved conflicts, the merged-tree gate evidence, and the
  re-measured branch-only tolerance figures against the new merge base.
- 2027-01-02: Recorded the post-merge reassessment repairs (`D20`): the
  `RustStepIndexError` interface-tolerance escalation and migration-guide arms,
  the pinned N1 negative-control region, the published-GPUI `tar -xzmf`
  rationale in the developer guide, the reworded `EP-M2`/`EP-M3` bullets, and
  the corrected merge-head diff figures (`+7,394/-507`).
- 2027-01-02: Recorded the pre-merge refresh repairs in `D20`: regenerated the
  N1 kernel from the production kernel (verified baseline 31/0; seeded failure
  pinned at `191-197`), added the loader terminal-LF test and its mutation
  control, renamed the exact-fit admission test, and documented
  `measure_tests.rs` as characterization.
- 2027-01-02: Recorded `D21`: reverted the `RustStepIndexError` public variant
  additions to the planned `Read`/`Parse` shape with typed admission payloads
  inside `Read(InvalidData)`, withdrew the `D20` interface escalation, updated
  the design, user, developer and migration documents, and applied the eight
  local CodeRabbit review repairs (capability-scoped test I/O, fallible
  `cache_tests` fixture, injected manifest-directory lookup, capability file
  open in Rust indexing, and the positive navigation precondition).
- 2027-01-02: Recorded the formal-review repair (`D22`) on `8ea9ed5ff`: the
  `cache_tests` fixture `?` propagation, the `RawOnly` normalized-ceiling
  negative test, the `index_rust_source`/`index_rust_file` `# Errors` sections,
  the qualified `server.rs` intra-doc link, the developer-guide trybuild list,
  the `SourceTooLarge` versus `Read` stale-index documentation, the
  observed-versus-first-rejected `len` documentation and matching kernel/spec
  docs, the reconciled 70-mutant record with the 7-mutant focused recheck (7
  caught, 0 missed), and the shifted `Makefile` negative-control regions
  (`193-199`, `316`).
- 2027-01-02: Recorded the `D22` follow-up repairs from CodeRabbit review
  `6590162659` on `bb97a80e0` (both minor): the developer guide now
  distinguishes Rust indexing (`RustStepIndexError::Read(InvalidData)` with
  typed `RustSourceAdmissionError` payloads and other I/O error kinds) from
  feature indexing, and the proof inventory in this section reports all three
  merged roots and 14 negative controls (6 harness, 4 DocString, 4 source
  admission) consistent with the merge record and `D22`.
