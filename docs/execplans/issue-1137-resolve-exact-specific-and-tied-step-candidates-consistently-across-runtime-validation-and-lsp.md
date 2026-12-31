# Resolve exact, specific, and tied step candidates consistently (#1137)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances (exception triggers)`, `Risks`, `Progress`,
`Surprises & discoveries`, `Decision log`, `Outcomes & retrospective`,
`Conformance basis`, and `Verification plan` must be kept up to date as work
proceeds.

Status: IN PROGRESS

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
  regex matching; adding exact priority there changes diagnostics or
  attachment outcomes for raw exact spellings that do not match their own
  regex. This compatibility change must be documented.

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
- [ ] Add cross-layer differential fixtures and property tests.
- [ ] Add the executable-fold Verus proof and proof evidence.
- [ ] Run mutation evidence, repository gates, CodeRabbit review, draft PR and
  merge flow.

## Surprises & discoveries

- At branch base `1bf8d5eab`, the #1135 worktree exists but has no committed
  changes, and no PR for #1135 is merged or open. The evidence revision in the
  issue (`5fb1b5fca`) is an ancestor of main and predates only dependency bumps
  and test-warming changes; the selection code is unchanged.
- The runtime `STEP_MAP` validates and rejects duplicate `(library, keyword,
  pattern)` keys during initialization, while direct unit tests in
  `validation/steps/tests/mod.rs` can register duplicate patterns in one
  library; a same-library duplicate is not reachable through the runtime
  registry but can be modelled in compile-time test fixtures.
- The server already deduplicates and sorts scenario scopes in
  `ScenarioScopeRegistry::libraries_for_feature`, but `StepDefinitionRegistry::steps_for_keyword_in_scope`
  still allows multiplied work on repeated entries; eligibility must remain
  distinct per definition identity.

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

## Outcomes & retrospective

Not yet complete. Implementation and verification are in progress.

## Conformance basis

Upstream requirements: issue #1137 acceptance criteria and #1134 programme
criteria (characterize callers first, one production owner, property tests
against an independent oracle, Verus proof for the production fold, targeted
mutations, compatibility evidence). Architecture references: RFC 0001
(`docs/rfcs/rfc-0001-explicit-step-library-scopes.md`), design document
section 2.3 "Lexical step-library scopes" and 3.9.1 "Registry lookup and usage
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
   libraries, same-spelling distinct libraries, a tie and misses; compare
   strict validation, executed handler and editor evidence; keep all-match
   navigation intact.

3. Negative controls and hygiene: run focused `cargo-mutants` over the fold and
   changed adapter logic, disposition survivors, run Verus proof, negative
   controls and trust audit (paired with #1147 multi-root support where
   available), and run repository formatting, lint, typecheck, test and
   documentation gates.

Expected evidence: focused crate tests and proptest output, cross-layer test
results, Verus transcripts with witnesses and zero trusted items, mutation
survivor disposition, and gate logs. Assumptions: candidate identities are
distinct eligible rows, scores are correctly constructed by adapters, and
regex matching is performed by the shared compiler/runtime adapters.
