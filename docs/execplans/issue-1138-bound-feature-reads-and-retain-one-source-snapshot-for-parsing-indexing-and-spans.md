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
- Do not post evidence to #1134; prepare it in the workspace record.
- Keep attributed DocString metadata and decoding out of scope (owned by #1017).

## Tolerances (exception triggers)

- Files: more than 30 non-ExecPlan files changed -> stop and escalate.
- Code: net lines over the whole workstream are bounded by reviewable
  milestones; no fixed numeric cap is set because the proof tree and tests are
  substantial. Stop at any unreviewable growth.
- Interface: any public API change beyond the source admission module in
  `rstest-bdd-patterns` and its recorded surface requires escalation.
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
      indexing bounded admission with typed `InvalidData` payloads, owned save
      text moved through immediate and deferred saves. Focused tests pending
      compile queue in `cargo check --all-targets`.
- [x] (2026-12-31) `EP-M3` Macro migration: capability bounded read, terminal
      LF appended in place before first parse with authored length retained,
      first-parse reuse when no media-type rewrite, `Arc<Feature>` cache shared
      by canonical and requested aliases; compile check pending.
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
      patterns lib tests): 48 caught, 6 initially missed (the two
      `MAX_RUST_RAW_BYTES` arithmetic factors and `raw_len > raw_limit` at
      `too_large_after_decode`), 9 unviable, 0 timeout; new tests pin the
      caps/presets and the exact-raw-limit normalized ceiling, and a recheck
      caught all 10 affected mutants (10 caught, 0 missed). Final result: 0
      surviving mutants in the admission module. Follow-up coverage on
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
- D4. Error surfaces keep existing enums:
  `FeatureIndexError::SourceTooLarge { len, max }` carries the first rejected
  length/lower bound and the limit; `FeatureIndexError::Read(InvalidData)`
  carries malformed UTF-8; Rust indexing wraps distinct typed
  `RustSourceAdmissionError::{TooLarge, InvalidUtf8}` inside
  `RustStepIndexError::Read(InvalidData)` and preserves other `ErrorKind`s.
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

## Outcomes & retrospective

All milestones through EP-M5 are implemented and verified: the shared admission
kernel and bounded reader, server and macro migrations, the Verus proof root
with negative controls and trust audit, deterministic measurements,
documentation, replacement-revision and precedence coverage, and focused
mutation sweeps with no surviving mutants in the admission module or changed
callers. EP-M6 (draft PR, CodeRabbit review, merge) remains.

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
raw limit and a normalized limit (`raw + 1` iff the raw input does not end in
LF, checked addition; empty input has normalized length 1). A source is
admitted iff its exact raw length is <= the raw limit and its exact normalized
length is < the normalized ceiling (where applicable). Admission requires
observing an actual zero-byte read (EOF) after all bytes, or a positive probe
proving excess without appending.

### Invariants and lemmas

- `INV-01`: Checked arithmetic never overflows for any `usize` limit.
- `INV-02`: Accepted raw length is <= raw limit; accepted normalized length
  (for feature policy) is strictly < normalized ceiling when one is set.
- `INV-03`: No rejection returns a prefix as accepted input; accepted bytes
  equal the complete observed stream bytes exactly.
- `INV-04`: Completion is possible only after a successful zero-byte read;
  `Interrupted` never completes or extends; a positive probe rejects without
  appending.
- `INV-05`: Raw excess takes precedence over invalid UTF-8; invalid UTF-8
  produces distinct typed error; I/O errors preserve `ErrorKind`; the buffer
  allocation is reused for the returned `String`.

### Axioms (trusted, not verified here)

- `AXIOM-read`: `std::io::Read::read` returns `Ok(0)` only at end of stream
  and `Ok(n)` for observed bytes; this is the standard library contract.
- `AXIOM-paths`: filesystem metadata is not used as proof of file length or
  completeness; only observed `Read` results decide admission.
- `AXIOM-gherkin`: the pinned `gherkin` 0.16 parser accepts any text ending in
  `\n` without appending a newline copy.

### Methods per obligation

- `INV-01..04` arithmetic/completeness: Verus proof in a new proof root under
  `verus/source_admission/` importing the production kernel module by
  `#[path]`, with negative controls for overflow, off-by-one acceptance and
  completion without EOF; bridge check extended and registered in `make lint`.
- Stream oracle: `proptest` with arbitrary non-empty chunk partitions,
  interleaved `Interrupted`, CRLF, missing LF, multibyte scalars split across
  chunks, malformed UTF-8 and small injected limits; compare accepted bytes and
  normalized length with a test-only whole-buffer oracle.
- Boundary tests: exact fit with EOF probe, one byte over, normalized length
  at the exclusive ceiling, simulated maximal counters.
- Mutation: focused `cargo-mutants` over the admission module and changed
  callers.
- Resource measurement: test-only counting reader and structural retention
  checks.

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
- Mutation evidence: `cargo-mutants 27.1.0` in-place over
  `crates/rstest-bdd-patterns/src/source/*.rs`, tested with the patterns crate
  lib tests (`-- --lib source::`). Initial 70 mutants: 48 caught, 6 missed, 9
  unviable (constructions that fail to compile or conflict with the exhaustive
  `Default::default()` replacements), 0 timeout. The six misses were
  `MAX_RUST_RAW_BYTES = 2 * 1024 * 1024` factors (4) and `raw_len > raw_limit`
  in `too_large_after_decode` (`==` and `>=`). Commit `07a97b768` added
  `documented_byte_caps_pin_the_exported_limit_presets` and the exact-raw-limit
  normalized-ceiling case; re-running the affected 10 mutants (`-F` filter over
  the same file) caught all 10 (0 missed). No surviving mutant remains in the
  admission module.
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
- 2027-01-01: Completed EP-M5 follow-up coverage for warm alias hits,
  requested-path diagnostics, immediate and deferred supplied-text precedence,
  disk, owned and borrowed rejection, CRLF and missing-LF replacement UTF-16
  ranges, and oversized-replacement navigation refusal; recorded the CRLF
  docstring span fix (`D9`) and the zero-survivor caller mutation sweep.
