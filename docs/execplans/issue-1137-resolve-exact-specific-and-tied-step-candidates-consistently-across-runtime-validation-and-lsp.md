# Resolve exact, specific, and tied step candidates consistently (#1137)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances (exception triggers)`, `Risks`, `Progress`,
`Surprises & discoveries`, `Decision log`, `Outcomes & retrospective`,
`Conformance basis`, and `Verification plan` must be kept up to date as work
proceeds.

Status: COMPLETE

Branch:
`issue-1137-resolve-exact-specific-and-tied-step-candidates-consistently-across-runtime-validation-and-lsp`

Issue: [#1137](https://github.com/leynos/rstest-bdd/issues/1137). Parent
programme tracker: [#1134](https://github.com/leynos/rstest-bdd/issues/1134).
Linked proof infrastructure issue:
[#1147](https://github.com/leynos/rstest-bdd/issues/1147).

## Purpose / big picture

A step definition should mean the same thing to macro expansion, runtime lookup
and editor diagnostics when the three layers have the same information. Today
the runtime implements one selection policy (exact text priority followed by a
maximum-specificity tie check), while compile-time validation branches on match
count and the language server scores matches twice while discarding scoring
errors. This work unifies the production selection decision in
`rstest-bdd-patterns` so every adapter consumes one pure resolution operation
over eligible candidate identities and scores, while preserving each layer's
boundaries: macro deferral on partial registries, all-match navigation, usage
tracking, and registration-time errors.

The observable outcome is that for equivalent complete candidate sets, strict
macro validation, runtime execution, and editor diagnostics agree on exact
priority, unique maximum, ties, and absence, retaining every tied identity and
stable diagnostics. Property tests and a Verus proof establish the selection
fold's invariants; mutation evidence and cross-layer fixtures tie the proof to
the actual callers.

## Constraints

- Preserve dependency direction: the shared owner is the low-level crate
  `rstest-bdd-patterns`; it must not depend on runtime, proc-macro, or LSP
  crates. Keep runtime selection independent of proc-macro and LSP types.
- Preserve current public API shapes and the workspace Rust 1.88 / `cargo-bdd`
  Rust 1.89 floors. Do not change existing public signatures or registries
  unless a deliberate compatibility change is documented in the decision log
  and user guide.
- Keep candidate identity separate from score. Use each adapter's original
  registered definition for identity and diagnostics; exclude repeated scope
  references before ranking; never deduplicate by pattern or score.
- Apply keyword and scope eligibility before ranking. Keep human-facing scope
  list formatting and use canonical ordering for candidate details.
- Preserve registration-time and indexing-time error reporting for fallible
  compile facts. Do not silently convert pattern/syntax errors into absence.
- Preserve intentional compile-time deferral when evidence is incomplete:
  unknown crate or unknown selected library; empty unscoped registry; conflict
  in language-server scenario bindings. Keep all-match navigation intact.
- Keep source files within the 400-line limit; add module-level and public
  Rustdoc comments, en-GB-oxendict spelling, and assertion diagnostic messages.
- Verification policy from #1134: no admissions and no trusted proof bodies;
  a passing model alone leaves a production claim open; distinguish candidate
  construction and regex matching from the proved selection rule.
- `make test` currently cannot be assumed to complete in one foreground call
  on this shared host; run gates sequentially in resumable stages and note any
  partial result honestly.

## Tolerances (exception triggers)

- If a public type or signature change is required to migrate a caller, stop
  and record the proposed compatibility change and its user-guide impact before
  proceeding.
- If the production fold cannot be verified directly by Verus without a
  disconnected model, a proof admission, or a trusted body, stop that proof
  milestone, record the obstacle, and keep the property and mutation evidence
  separately.
- If an end-to-end fixture exposes a cross-layer behavioural divergence that
  cannot be attributed to intentional compatibility, record it in the decision
  log and resolve it before continuing.
- If a gate fails for an infra reason unrelated to the change, capture the
  exact failing command and log location; do not suppress it or widen tests to
  work around it.

## Risks

- The prerequisite #1135 (shared step-pattern lexer and compiler facts) has not
  landed at the branch base `1bf8d5eab`; the issue plan says not to introduce a
  second parser or score calculator while waiting. Until #1135 lands, this
  branch can use only the existing `SpecificityScore` and compiler entry
  points, and must keep its changes to the resolution layer additive so they do
  not conflict with #1135.
- `make test` includes nested Cargo preparation and trybuild steps that are
  expensive in the shared compile queue; a single foreground run may exceed
  harness limits. Use focused crate tests for iterative work and stage larger
  gates.
- The Verus proof must import the executable Rust fold, not a copy; the
  repository currently has one proof root (`verus/harness_borrow/main.rs`), and
  multi-root registration belongs to #1147.
- The language server currently distinguishes a raw exact pattern hit through
  regex matching; adding exact priority there changes diagnostics or attachment
  outcomes for raw exact spellings that do not match their own regex. This
  compatibility change must be documented.

## Progress

- [x] (2026-12-30) Branch renamed to
  `issue-1137-resolve-exact-specific-and-tied-step-candidates-consistently-across-runtime-validation-and-lsp`,
  Lody session renamed, and session link posted to issue #1137.
- [x] (2026-12-30) Inspected current production owners and callers:
  `crates/rstest-bdd-patterns/src/specificity.rs`,
  `crates/rstest-bdd/src/registry/selection.rs`,
  `crates/rstest-bdd-macros/src/validation/steps/{mod.rs,scoped.rs}`,
  `crates/rstest-bdd-server/src/handlers/diagnostics/{table_docstring.rs,compute.rs}`,
  and `crates/rstest-bdd-server/src/handlers/implementation.rs`.
- [x] (2026-12-31) Record the complete-versus-partial decision table in
  `docs/step-resolution-decision-table.md` and index it in `docs/contents.md`.
- [x] (2026-12-31) Add the pure resolution operation in
  `crates/rstest-bdd-patterns/src/resolution.rs` with `score.rs`,
  `resolution_tests.rs`, and `resolution_props.rs`; the patterns crate unit
  tests (98 passed) and doctests (23 passed, 5 ignored) pass.
- [x] (2026-12-31) Migrate runtime lookup, unscoped and scoped macro
  validation, and editor diagnostics (`compute.rs`, `table_docstring.rs`) to
  `resolve_candidates`; the workspace `cargo check` for the three crates exits
  0.
- [x] (2026-12-31) Add cross-layer differential fixtures and property tests:
  `crates/rstest-bdd/tests/scoped_resolution_parity.rs` (runtime scoped
  fixture, reversed registration/scope order, repeated libraries, tie
  diagnostics, handler execution and the `unused_steps()` usage state), the
  editor parity and navigation tests in
  `crates/rstest-bdd-server/src/handlers/diagnostics/tests/resolution_parity*.rs`,
  the raw-exact and library-deferral macro unit tests in
  `crates/rstest-bdd-macros/src/validation/steps/tests/mod.rs`, and the
  `proptest` suite in `crates/rstest-bdd-patterns/src/resolution_props.rs`.
- [x] (2026-12-31) Add the executable-fold Verus proof in
  `verus/step_resolution/` with the bridge checker
  `scripts/verus_step_resolution_bridge.py`, multi-root `VERUS_PROOF_FILES`
  wiring, negative controls, and trust audit (`47fd12cee`, `0462dd003`).
- [x] (2026-12-31) Re-run the Verus proof evidence on the rebased tree:
  `make -B verus` reports 43 verified (0 errors) for `verus/harness_borrow` and
  45 verified (0 errors) for `verus/step_resolution`; `make -B verus-negative`
  matches all 11 seeded negative-control regions at that revision;
  `make -B verus-trust-audit` reports 0 trusted items for every root and
  negative control (13 roots); the bridge checker
  `scripts/verus_step_resolution_bridge.py` exits 0. The control set was later
  extended to 12 controls and 14 trust roots (see below).
- [x] (2026-12-31) Run `cargo-mutants` over
  `crates/rstest-bdd-patterns/src/{resolution,score}.rs` (35 mutants, copy mode
  in a detached scratch worktree, offline nextest): 22 caught, 7 unviable, 3
  missed, 3 timeout. The 3 missed (score.rs 98:35 `<=`, 104:39 `>=`, 110:45
  `<=`) are equivalent mutants: each sits inside an outer `!=` guard, so the
  boundary operator cannot change the outcome. Two timeouts (`resolution.rs`
  227:18 and 286:14, `+=` mutated to `*=`) are non-terminating loop-counter
  mutants caught by the per-test timeout; the third (185:20 `<=`) hit
  build-lock starvation during the contended run and is caught when rerun in
  isolation. First-pass survivors in `cmp_score` prompted the property-test
  commit `c2c042c2d` and the oracle polarity fix `f97706f1b`.
- [x] (2027-01-01) Run repository gates (`make check-fmt`, `make lint`,
  `make typecheck`, `make test`), CodeRabbit review, draft PR and merge flow on
  head `479387535`. `make check-fmt`, `make lint`, `make markdownlint` and
  `make typecheck` exit 0. `make test` ran nextest (4076 + 1265 + 3 tests
  passed, 22 + 11 + 1273 skipped), workspace doctests, the no-default-features
  leg and fixture lockfile checks with no failure; its final
  `pytest scripts/tests` step reported one Hypothesis timing flake
  (`DeadlineExceeded`, 329 ms against a 200 ms deadline on a contended host) in
  the unchanged `test_fixture_cache_receipt_properties.py`. The same test and
  the full `pytest scripts/tests` suite (1161 passed) pass on rerun at the same
  revision. `make -B verus` reports 43 + 48 verified (0 errors),
  `make -B verus-negative` matches all 11 seeded regions at that revision and
  `make -B verus-trust-audit` reports 0 trusted items across 13 roots (later
  extended to 12 controls and 14 roots, below).
- [x] (2027-01-01) Code-review remediation: two `coderabbit review --agent`
  passes produced 23 + 4 findings, all addressed in the tree (oracle
  independence, server scoring split, bridge contract split, parity assertion
  discriminators, enclosing multi-line item header detection, Python lint
  fixes). CodeScene check passed on the new head.
- [x] (2027-01-01) Assessment follow-up on head `e36dbae0e`: added seeded
  negative control S5 (reversed exact priority,
  `verus/step_resolution/negative/s5_resolution.rs`) and strengthened the S0
  vacuity probe with `requires is_resolution_of(rows, resolution)`, raising the
  Verus control set to 12 and trust roots to 14; gave property-generated
  definitions positional distinct identities; described the witnesses as
  specification instantiations whose executable link is the production
  contract; added raw-exact execution regression fixtures in the runtime
  (`tests/raw_exact_execution.rs`), macro validation (`tests/raw_exact.rs`) and
  server parity fixture, and documented the execution consequence in the user
  guide and decision table; rewrote the server parity test to assert production
  diagnostics directly instead of computing outcomes with a test-only resolver;
  documented the strict-fixture limitation and cross-layer corpus gap in the
  decision table. Committed as `e2e886bd6` (checkpoint), followed by a
  CodeScene-required helper split in `e23b6cee9` and the empty CI-run commit
  `c4aaa9c51`.
- [x] (2027-01-01) Re-ran the focused tests and proof gates on the follow-up
  tree: `cargo test -p rstest-bdd-patterns --lib` 101 passed; raw-exact macro
  test 2 passed; server `resolution_parity` tests 4 passed; runtime
  `raw_exact_execution` 2 passed and `scoped_resolution_parity` 6 passed.
  `make -B verus` 43 + 48 verified (0 errors); `make -B verus-negative` all 12
  seeded controls matched (including S5 at `s5_resolution.rs:170:38` and S0 at
  `s0_probe.rs:22:12`); `make -B verus-trust-audit` 0 trusted items across 14
  roots; the bridge checker exits 0 under the repository Python 3.14. Clippy
  `--workspace --all-targets --all-features -- -D warnings`, rustdoc, Python
  lints, `make check-fmt`, `make spelling` and `make markdownlint` exit 0.
- [x] (2027-01-01) Second assessment round on head `2f48b50cc`: the proof
  follow-up cleared (`proof-1137-2f48b50cc-1`, verdict satisfactory). The
  ExecPlan follow-up accepted the four prior dispositions and raised three
  remaining gaps: scope permutation and consistent scope-library generation in
  the property tests, the tracker evidence comment still naming an older head,
  and the raw-exact navigation assertion checking only a count. Addressed the
  property generator (unique library entries in the scope, scope-order
  permutation in the permutation property) and the navigation assertion (exact
  location of the single regex match, line 9, for the raw-exact phrase) in
  `895b827de`, refreshed the #1134 evidence comment, and refreshed the
  ExecPlan; the strict-fixture limitation, shared-corpus gap and adapter
  mutation campaign remain recorded limits/follow-ups.
- [x] (2027-01-01) Hosted lint on `948a9f285` failed Whitaker
  `module_max_lines`: `crates/rstest-bdd-patterns/src/resolution_props.rs` had
  grown to 406 lines against the 400-line module limit. Split the specificity
  and rank ordering properties into the sibling
  `crates/rstest-bdd-patterns/src/resolution_rank_props.rs` (121 lines),
  declared in `lib.rs`, and moved `oracle_score_order` there as `pub(super)`;
  `resolution_props.rs` is now 301 lines and no behaviour changed. Committed as
  `bf693d680`; crate unit tests (101 passed), Clippy on the crate and
  `cargo fmt --check` pass, and hosted CI and Proofs are re-run on the new head.
- [x] (2027-01-02) Add one shared cross-layer corpus at
  `crates/rstest-bdd/tests/fixtures/step-resolution-corpus/` (`steps.rs`,
  `scenarios.feature`, `scenarios_global.feature`, `binding.rs`,
  `binding_global.rs`, `outcomes.tsv`, `outcomes.rs`) and drive all three
  production entry points from it: runtime lookup/execution in
  `crates/rstest-bdd/tests/shared_resolution_corpus.rs`, scoped and global
  strict macro validation in
  `crates/rstest-bdd-macros/src/validation/steps/tests/shared_corpus.rs`, and
  editor diagnostics in
  `handlers/diagnostics/tests/shared_corpus_resolution.rs` inside the server
  crate. The corpus has nine scoped and nine global scenarios covering exact
  priority, typed vs generic, more literals, a tie, raw exact whose regex
  rejects its text, absence, keyword mismatch, global vocabulary and docstring
  attachment; the scoped binding reverses library order and the runtime test
  repeats the scope path in forward, reversed and repeated library order. All
  three tests pass and the three crates pass Clippy with `-D warnings`.
- [x] (2027-01-02) Disposition prerequisite #1135 against the original issue.
  PR #1165 is open, not draft, head `c2c28243a`, base `b70efb1a`, merge state
  `DIRTY`/`CONFLICTING`; it is not merged and is not a base of this branch. Its
  `CompiledPattern` single-lex pass owns the double lexing/score computation
  concern; #1137 stays additive and consumes `SpecificityScore` and regex
  eligibility from the existing entry points without duplicating the lexer or
  score calculator (decision D14).
- [x] (2027-01-02) Re-run `cargo-mutants` over
  `crates/rstest-bdd-patterns/src/{resolution,score}.rs` at head `704be2e64`
  (scratch worktree, in-place, warm target, `-p rstest-bdd-patterns --lib`,
  `--all-features`): 43 mutants, 33 caught, 9 unviable, 1 timeout, 0 missed.
  The timeout is `resolution.rs:255:18` (`+=` mutated to `*=` in
  `best_candidate`, a non-terminating loop-counter mutation caught by the 600 s
  test timeout); the nine unviable mutants are type-invalid or
  `Default::default()` replacements that do not compile. No survivor required a
  new test; the earlier fold run's three missed `cmp_score` boundary mutants
  are now all caught by the property tests.
- [x] (2027-01-02) Adapter `cargo-mutants` campaign at head `704be2e64`
  (changed adapter logic, 95 in-diff mutants across 12 files) in the detached
  scratch worktree with a warm target:
  - macros (`-p rstest-bdd-macros --lib`, 44 mutants): 25 caught, 13 unviable,
    6 missed. The six survivors were `registration.rs:59`
    (`CrateDefs::is_empty -> false`), `registration.rs:101` (`&& -> ||` in
    `matching_unselected`), `registration.rs:105` (`== -> !=` on the raw-exact
    comparison), and three `format_span_location` survivors (`String::new()`,
    `"xyzzy".into()`, and deleting the `(0, 0)` arm). `format_location` split
    and the `registry_hints.rs` regressions in commit `eeb6f91e6` cover those
    paths; filtered re-run confirms the six are now caught (see the re-run
    item below).
  - server (`-p rstest-bdd-server --lib`, 35 mutants): 29 caught, 6 unviable,
    0 missed.
  - runtime (`-p rstest-bdd --lib` plus the seven resolution integration test
    targets, 16 mutants): 11 caught, 5 unviable, 0 missed.
- [x] (2027-01-02) Filtered macro re-run at head `eeb6f91e6` for the six
  survivors of the `704be2e64` macros chunk. The macro adapter now has 30
  mutants in `registration.rs` (the `format_location` split adds four: two for
  `format_location`, two for `format_span_location`); the re-run filtered to the
  `is_empty`, `matching_unselected` keyword and raw-exact conditions, and the
  `format_location`/`format_span_location` mutants: 8 mutants, 8 caught, 0
  missed. Every `704be2e64` macro survivor is killed by the `eeb6f91e6`
  regressions, and no survivor remains to disposition.

## Surprises & discoveries

- At branch base `1bf8d5eab`, the #1135 worktree exists but has no committed
  changes, and no PR for #1135 is merged or open. As of 2027-01-02, #1135 is PR
  #1165 (open, not draft, head `c2c28243a`, base `b70efb1a`);
  `mergeStateStatus` is `DIRTY` with a conflict against main, so it is not yet
  landed. Its `CompiledPattern` performs a single lex pass that computes
  specificity, placeholder occurrences and the compiled regex together, and its
  macro validation still uses capture counting; it does not include
  `resolution.rs`/`score.rs` from this branch. The evidence revision in the
  issue (`5fb1b5fca`) is an ancestor of main and predates only dependency bumps
  and test-warming changes; the selection code is unchanged.
- The runtime `STEP_MAP` validates and rejects duplicate
  `(library, keyword, pattern)` keys during initialization, while direct unit
  tests in `validation/steps/tests/mod.rs` can register duplicate patterns in
  one library; a same-library duplicate is not reachable through the runtime
  registry but can be modelled in compile-time test fixtures.
- The server already deduplicates and sorts scenario scopes in
  `ScenarioScopeRegistry::libraries_for_feature`, but
  `StepDefinitionRegistry::steps_for_keyword_in_scope` still allows multiplied
  work on repeated entries; eligibility must remain distinct per definition
  identity.
- Raw exact eligibility was missing from the macro validators and the server's
  `has_matching_feature_step` prefilter: they only tested the compiled regex,
  so an exact pattern whose regex did not match its own text (for example text
  with regex metacharacters) could miss a registered exact step. All four
  layers now use `pattern == text || regex.is_match(text)` for eligibility,
  while the runtime keeps its exact fast path and all-match navigation remains
  regex-only by design.
- The editor's all-match navigation returns both locations of a duplicated
  global step even though the runtime `STEP_MAP` rejects duplicate keys during
  initialization; the navigation contract is intentionally "every regex match"
  and is covered by `resolution_parity_navigation.rs`.
- The `trybuild` strict-validation fixtures do not run with
  `strict-compile-time-validation` in the default test invocation: `rstest-bdd`
  only enables `compile-time-validation` on its macro dev-dependency, and
  `trybuild` filters the test binary's fingerprint features against the
  generated manifest, which copies `rstest-bdd`'s features. Adding forwarding
  features to `rstest-bdd/Cargo.toml` either fails the manifest's optional
  dependency rule or unifies `compile-time-validation` into direct
  `cargo test -p rstest-bdd` builds and breaks existing scoped contract tests
  (`step_libraries.rs` expects compile-time scoped ambiguity to remain a
  runtime error there). The feature wiring is left unchanged; strict scoped and
  unscoped validation is exercised through
  `cargo test -p rstest-bdd-macros --all-features --lib`.
- The server crate has no `rstest-bdd`/`rstest-bdd-macros` dev-dependency (and
  adding one would invert the dependency direction or require patching the
  workspace root), so the server parity tests drive the real server discovery,
  scope and diagnostic APIs against a temporary workspace fixture rather than
  sharing runtime test helpers.
- Direct per-crate `cargo test -p rstest-bdd --test ...` builds unify fewer
  features than `cargo test --workspace --all-features`; a test that passes
  after `cargo check --workspace --all-features` still needs its own per-crate
  invocation to prove the default feature set compiles.
- `make update-public-api` stalled while bootstrapping its `uv` tool
  environment; `tools/public-api/rstest-bdd-patterns.api` was extended by hand
  and then regenerated with
  `scripts/check_public_api.py --config tools/public-api/patterns.toml --update`,
  which also folded in the new public functions (`resolve_candidates`,
  `CandidateRank::cmp_rank`, `SpecificityScore::cmp_score`).
  `scripts/check_doc_examples.py` passes over the new public functions.
- `cargo mutants --in-place` under the shared build queue ran slowly (each
  mutant rebuild took 90-180 s and two mutants hit the 60 s test timeout), so
  the mutation run was moved to a detached scratch worktree with copy-mode and
  the workspace target directory.
- First-pass `cargo-mutants` survivors in `SpecificityScore::cmp_score`
  (`<`/`>` comparison operators at lines 98, 104 and 110) were not observed by
  the existing specificity example tests because every existing comparison had
  a strict difference in the first differing field and no test tied a
  placeholder/typed comparison in the opposite direction. New properties compare
  `cmp_score` with an independent lexicographic oracle over all field
  combinations.
- Hosted CI on the rebased head exposed three independent defects. The
  `published-gpui` fixture target restored from `main`'s cache reused a stale
  `rstest-bdd-patterns` build because `.crate` extraction preserves its 2006
  archive mtime, which is older than the restored artefacts; staging now
  touches extracted files before the fixture builds. Two Windows bridge tests
  wrote Windows-separated `#[path]` strings into a Rust source fixture; the
  fixture now emits POSIX paths like the checked-in proof root. The recorded
  `tools/public-api/rstest-bdd.api` still named the old
  `specificity::SpecificityScore` path, and was regenerated with
  `make update-public-api`.

- Raw exact priority has a concrete execution consequence that the earlier
  fixtures did not expose: a definition whose literal pattern text equals the
  step text but whose compiled regex rejects that text is selected and accepted
  by validation, then fails at placeholder extraction with a pattern-mismatch
  error instead of falling through to another definition. The new runtime,
  macro and server regression fixtures pin this behaviour.
- The server parity test originally recomputed each phrase's outcome with a
  test-only eligibility-and-fold resolver; it now reads the production
  unimplemented and attachment/ambiguity diagnostics directly, so the editor
  evidence no longer depends on a parallel implementation of the selection rule.
- The Verus witnesses instantiate the specification predicate rather than
  calling the executable resolver, and the tied witness constrains its index
  vectors by view equality. The executable correspondence is carried by the
  production contract in `resolution.rs`; the witness docs and ExecPlan now
  state this division explicitly.
- Adapter mutation testing is recorded as outstanding verification rather than
  claimed: the fold campaign completed, but the roughly 95 in-diff adapter
  mutants across 12 files need a detached scratch-worktree campaign under the
  shared compile queue. Per-adapter fixtures and the seeded negative controls
  are the compensating evidence, and the follow-up is tracked under #1134.

## Decision log

- D1 (2026-12-30): Treat runtime semantics as the precedence of record for
  equivalent complete candidate sets: raw exact pattern text first (nonempty
  exact class), then specificity score maximum (more literal characters, fewer
  placeholders, more typed placeholders), then tie failure; no match is
  missing. This is the existing public contract in RFC 0001 and the runtime
  selector.
- D2 (2026-12-30): Put the pure resolution operation in `rstest-bdd-patterns`
  (not a new crate) because it already owns `SpecificityScore`,
  `compile_regex_from_pattern`, and pattern facts used by runtime, macros and
  server; adding a crate would duplicate dependency ownership and violate the
  reuse policy.
- D3 (2026-12-30): Do not duplicate #1135's pattern lexer or introduce a second
  score calculator. Use the existing `SpecificityScore::calculate` and
  compile-entry points until #1135 lands; the resolution layer accepts scores
  and eligible identities, keeping score construction outside the fold.
- D4 (2026-12-30): Preserve current public shapes and add the new API as
  additional opt-in items; any type changes required by callers will be
  recorded as implementation detail where private, or escalated as a
  compatibility change where public.
- D5 (2026-12-30): Treat a scoring-only failure on an otherwise eligible
  candidate with the runtime default score, with the boundary warning/error
  behaviour preserved; invalid pattern compilation remains on the existing
  registration/indexing error path and does not become an eligibility miss.
- D6 (2026-12-31): Align eligibility on `pattern == text || regex.is_match`
  across macro validation, editor diagnostics and editor implementation
  prefiltering, and keep all-match navigation regex-only. The runtime already
  admitted raw exact matches through its fast path, so this is the
  compatibility alignment required by issue #1137; the user guide and decision
  table record the observable change (a registered exact spelling now counts as
  eligible even when its compiled regex would reject the same text).
- D7 (2026-12-31): Keep tied candidates in the resolver in input order, and
  give each adapter a stable canonical order for its own diagnostics: runtime
  sorts by (library, pattern, file, line) before building `StepLookupError`;
  scoped macro validation sorts by (library, pattern, source location); the
  server sorts its `Ambiguous step implementation` message by (library,
  pattern, path, line, column). Each ordering is covered by a fixture that
  reverses registration or scope order and observes the same message.
- D8 (2026-12-31): Do not change `rstest-bdd`'s feature wiring to make the
  conditional strict `trybuild` fixtures run; document the gap in the decision
  table and ExecPlan and rely on the macro crate's `--all-features` unit tests
  for strict scoped validation evidence. Revisit if a dedicated feature
  forwarding design that preserves `step_libraries.rs` contract expectations
  and direct per-crate test builds is agreed.
- D9 (2026-12-31): Do not wait for #1135 to land before completing #1137. The
  resolution layer accepts `SpecificityScore` and eligibility booleans and does
  not lex or score patterns itself, so it will consume #1135's facts without
  re-computing them when that work merges; score construction stays in
  `SpecificityScore::calculate` and the existing compile entry points.

- D10 (2027-01-01): Keep raw-exact priority aligned across layers rather than
  adding an execution-viability diagnostic or suppressing the exact match when
  its regex rejects the text. Document the execution consequence in the user
  guide and decision table and pin it with runtime, macro and server regression
  fixtures. This preserves the runtime's existing fast-path semantics and
  avoids inventing a second eligibility rule.
- D11 (2027-01-01): Record the focused adapter mutation campaign as outstanding
  verification with its obstacle and follow-up rather than claiming coverage
  from the shared-fold run. The fold campaign, Verus proof, seeded negative
  controls and per-adapter production-entry-point fixtures are the compensating
  evidence; the adapter campaign runs separately in a detached scratch worktree.
- D12 (2027-01-01): Keep the three layer fixtures separate and record the
  cross-layer corpus gap in the decision table. A single shared fixture crate
  would add a workspace member and dependency edges solely for tests; the
  decision table maps the equivalent candidate classes and names the shared
  fold's property and proof evidence instead.
- D13 (2027-01-02): Supersede D12's corpus gap with a shared fixture
  directory rather than a shared fixture crate. The corpus lives under
  `crates/rstest-bdd/tests/fixtures/step-resolution-corpus/` inside the existing
  `rstest-bdd` crate (no new workspace member, no new dependency edge); the
  macro and server tests embed the same files with `include_str!` and
  `#[path]`. This follows the existing macro-crate pattern of reading runtime
  fixtures through relative paths and lets all three production entry points
  consume one vocabulary and one outcome table.
- D14 (2027-01-02): Keep #1137 additive with respect to #1135 (PR #1165).
  #1137 does not introduce a second pattern lexer or specificity calculator;
  each adapter still obtains `SpecificityScore` and regex eligibility from its
  existing shared-pattern entry points and passes them to `resolve_candidates`.
  The double lexing between the macro pattern parser and `SpecificityScore` is
  #1135's scope; #1137 consumes compile facts once #1135 lands and is not
  blocked on the conflicted prerequisite. This keeps the original issue's
  single-owner requirement satisfied without duplicating #1135's work.

## Outcomes & retrospective

The shared resolution operation lives in `rstest-bdd-patterns` (`CandidateRank`,
`CandidateResolution`, `resolve_candidates`), and runtime lookup, unscoped and
scoped macro validation, and the language server's attachment and unimplemented
diagnostics consume it. The behavioural compatibility change (raw exact
spelling eligibility aligned across macro validation and the editor prefilter)
is recorded in the decision table and user guide, including the execution
consequence when a raw-exact definition's regex rejects its own text. Property
tests compare the production fold against an independent filter-and-sort
oracle; the Verus proof verifies the executable fold with no trusted items and
twelve seeded negative controls (including reversed exact priority and a
strengthened S0 probe); mutations prompted two property-test commits.
Cross-layer fixtures compare strict validation, executed steps (including usage
tracking), raw-exact execution failure, and editor diagnostics and navigation;
the shared corpus under
`crates/rstest-bdd/tests/fixtures/step-resolution-corpus/` now drives all three
production entry points with one vocabulary and one outcome table. The
prerequisite #1135 (PR #1165) is dispositioned as additive (D14); its single-lex
`CompiledPattern` remains its own scope. The focused mutation campaigns are
complete: fold 43 mutants (33 caught, 9 unviable, 1 timeout, 0 missed), macros
44 (25 caught, 13 unviable, 6 missed), server 35 (29 caught, 6 unviable, 0
missed), runtime 16 (11 caught, 5 unviable, 0 missed). The six macro survivors
were specification gaps covered by commit `eeb6f91e6`; the filtered re-run at
that head caught all eight selected mutants (0 missed), leaving no survivor to
disposition.

Remaining work is the PR review/merge flow; the `pytest` timing flake is a
host-contention artefact of an unchanged test, recorded above with its rerun
evidence.

## Conformance basis

Upstream requirements: issue #1137 acceptance criteria and #1134 programme
criteria (characterize callers first, one production owner, property tests
against an independent oracle, Verus proof for the production fold, targeted
mutations, compatibility evidence). Architecture references: RFC 0001
(`docs/rfcs/rfc-0001-explicit-step-library-scopes.md`), design document section
2.3 "Lexical step-library scopes" and 3.9.1 "Registry lookup and usage
tracking", `docs/users-guide.md` step libraries and registry lookups sections,
and `docs/rstest-bdd-language-server-design.md` for editor scope behaviour.
Verification guidance: `docs/testing-strategy.md` (mutation and negative
controls) and `AGENTS.md` testing policy.

## Verification plan

Obligations:

1. Pure selection fold: for any eligible candidate identity/rank multiset,
   selection returns Missing when empty, Unique when there is exactly one
   maximum, and Tied retaining exactly the maximal identities otherwise.
   Methods: named tests and `rstest` tables for exact, unique, tied, empty and
   error cases; `proptest` over candidate multisets with an independent
   filter-and-sort oracle (permutation invariance, repeated-library
   idempotence, invariance under inserting an ineligible or strictly worse
   candidate); Verus proof for the executable fold (maximality, exactness of
   retained class, uniqueness iff one eligible maximum; empty, unique, tied,
   exact witnesses). Candidate construction, scope eligibility and regex
   matching remain adapter responsibilities and are tested through production
   entry points.

2. Adapter parity: runtime lookup, unscoped and scoped compile-time validation,
   and editor attachment/unimplemented diagnostics agree on exact priority,
   unique winner, ties, absence and error deferral for equivalent candidate
   sets. Methods: end-to-end fixtures with overlapping literal, typed and
   generic definitions, reversed registration and scope order, repeated
   libraries, same-spelling distinct libraries, a tie, misses and raw-exact
   text whose regex rejects itself; compare strict validation, executed handler
   evidence (including the raw-exact execution failure), and production editor
   diagnostics and navigation; keep all-match navigation intact. The shared
   corpus at `crates/rstest-bdd/tests/fixtures/step-resolution-corpus/` now
   drives all three production entry points from one vocabulary and one outcome
   table; the per-layer fixtures remain as additional targeted cases.

3. Negative controls and hygiene: run focused `cargo-mutants` over the fold and
   changed adapter logic, disposition survivors, run Verus proof, negative
   controls and trust audit (paired with #1147 multi-root support where
   available), and run repository formatting, lint, typecheck, test and
   documentation gates. Status: the fold campaign is complete at head
   `704be2e64` (43 mutants: 33 caught, 9 unviable, 1 timeout, 0 missed) and the
   adapter campaigns are complete at the same head (macros 44: 25 caught, 13
   unviable, 6 missed; server 35: 29 caught, 6 unviable, 0 missed; runtime 16:
   11 caught, 5 unviable, 0 missed). The six macro survivors were real
   specification gaps; commit `eeb6f91e6` adds the regressions and a filtered
   re-run at that head catches all eight selected mutants (0 missed).

Expected evidence: focused crate tests and proptest output, cross-layer test
results, Verus transcripts with witnesses and zero trusted items, mutation
survivor disposition, and gate logs. Assumptions: candidate identities are
distinct eligible rows, scores are correctly constructed by adapters, and regex
matching is performed by the shared compiler/runtime adapters.

## Revision note

2026-12-31: Rebased onto `origin/main` at `4ba7d0610` and updated the Progress,
Surprises & discoveries and Decision log with the completed parity fixtures,
proof wiring, feature-wiring limitation, and mutation/gate work remaining.
Later the public API record was regenerated and the Verus evidence re-run on
the rebased tree; mutation survivors prompted a property-test commit
(`c2c042c2d`).

2027-01-01: Gate and review remediation complete on head `479387535`; recorded
the gate results (including the unchanged-test Hypothesis timing flake and its
clean rerun) and the CodeRabbit/CodeScene remediation. Status moves to COMPLETE
pending the merge flow.

2027-01-01: Rebased onto `origin/main` at `dd0e0277e` (head `74e58b5b4`).
Hosted CI for `74e58b5b4` failed on three independent defects — stale
published-GPUI fixture sources from the restored cache, Windows `#[path]`
separators in the bridge test fixture, and the unregenerated public-API record
— each repaired above with no change to the production resolution behaviour.

2027-01-01: Assessment follow-up on head `e36dbae0e`. Added the S5 reversed
exact-priority negative control and strengthened the S0 vacuity probe (12
controls, 14 trust roots); made property definition identities positionally
distinct; clarified that the witnesses instantiate the specification while the
production contract links it to executable code; documented and regression
tested the raw-exact execution consequence across runtime, macro and server
fixtures; rewrote the server parity test to assert production diagnostics
directly; documented the strict-fixture limitation and cross-layer fixture gap
in the decision table; and recorded the focused adapter mutation campaign as
outstanding verification with its obstacle, compensating evidence and
follow-up. Status remains COMPLETE pending the merge flow.

2027-01-01: Second assessment round on head `2f48b50cc`. The proof assessment
cleared (`proof-1137-2f48b50cc-1`). The ExecPlan follow-up accepted the four
prior dispositions and raised three remaining gaps, addressed by `895b827de`:
distinct scope library entries and a scope-order permutation property in
`resolution_props.rs`, the raw-exact navigation assertion now checking the
exact returned location, and refreshed #1134 tracker evidence, decision-table
mutation note and this revision note.

2027-01-01: Hosted lint on `948a9f285` flagged the 406-line
`resolution_props.rs` module. Its specificity and rank ordering properties
moved unchanged to the sibling `resolution_rank_props.rs`, leaving
`resolution_props.rs` at 301 lines; committed as `bf693d680`. The plan revision
changed only to record this repair.

2027-01-02: Added the shared cross-layer corpus (commit `72e4f30b1`,
superseding D12 with D13) and recorded the #1135 disposition as D14: PR #1165
is open, non-draft, head `c2c28243a` and conflicting; its single-lex
`CompiledPattern` remains its own scope and #1137 stays additive. The detached
mutation worktree's warm `target/` was removed by the host `rust-cleanup`
pressure sweep at 01:18, so the fold and adapter mutation campaigns were re-run
from a fresh warm build at head `704be2e64`. Fold: 43 mutants, 33 caught, 9
unviable, 1 timeout, 0 missed. Macros: 44 mutants, 25 caught, 13 unviable, 6
missed. Server: 35 mutants, 29 caught, 6 unviable, 0 missed. Runtime: 16
mutants, 11 caught, 5 unviable, 0 missed. The six macro survivors exposed real
gaps in registry skip, unselected-hint filtering and span-location rendering;
commit `eeb6f91e6` adds `registry_hints.rs` and splits `format_location`; a
filtered re-run of those mutants at that head caught all eight selected mutants
(0 missed).

2027-01-02: Rebased again onto `origin/main` at `2165c66b0` (after PRs #1186
and #1173/#1138). Overlapping main changes were reconciled: the Makefile,
workflow filters, Verus README, developers' guide, and public-API recording now
carry both the `source_admission` root and the `step_resolution` root, with
`VERUS_EXTRA_PROOF_FILES` and `VERUS_STEP_RESOLUTION_PROOF_FILE` both included
in `VERUS_PROOF_FILES`; the `source` module's public items were added to the
`rstest-bdd-patterns` API recording in generator order. The duplicate
`find ... -exec touch` staging stamp from the earlier repair was removed
because main's `tar -xzmf` already stamps mtimes and the second touch defeated
the negative control in `scripts/tests/test_published_gpui_staging_mtime.py`.
Commit hashes cited in this plan were remapped to the replayed history:
`72e4f30b1` (shared corpus), `704be2e64` (mutation campaign head) and
`eeb6f91e6` (registry-hints repair). Earlier hashes in older revision notes
refer to superseded pre-rebase history.
