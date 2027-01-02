# Share step-name inference and parameter binding facts between macros and the language server

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Tracking issue: <https://github.com/leynos/rstest-bdd/issues/1136>

Part of the NIH (not invented here) reduction programme tracked by
<https://github.com/leynos/rstest-bdd/issues/1134>. That tracker's verification
and compatibility criteria apply here. The prerequisite is
<https://github.com/leynos/rstest-bdd/issues/1135>, which replaces the macro
placeholder parser with the shared `rstest-bdd-patterns` lexer and compiler and
is being implemented concurrently.

## Purpose / big picture

A step definition should mean the same thing to macro expansion, runtime
lookup, and editor diagnostics when they have the same information. Today two
frontends decide the spelling of a step pattern and the way parameters bind to
it with separate code:

- The macro strips a Rust raw-identifier prefix (`r#type` becomes `type`) and
  then turns every underscore into a space before inferring a pattern from a
  function name. The language server's indexer only turns underscores into
  spaces, so it records the pattern `r type logs in` for `fn r#type_logs_in()`
  while the macro registers `type logs in`.
- The macro and the server both decide when an explicit literal is ignored in
  favour of the inferred name (missing argument, empty `()`, or a string
  literal of whitespace only) and that an explicit empty literal `""` is
  preserved.
- The macro's signature classifier and the server's
  `placeholder-count-mismatch` diagnostic both compare pattern placeholder
  names with Rust parameter names by stripping at most one leading underscore,
  but each owns its own copy of that rule.

After this change, `rstest-bdd-patterns` owns one pure spelling policy and one
binding-facts derivation, and both frontends call it. The macro keeps building
an inferred pattern literal at the identifier's source span and keeps its
compile-time diagnostics. The language server reports the corrected regex and
pattern for raw-identifier step functions and emits the signature diagnostic
only when the index proves a binding is missing. A user can define
`#[when] fn r#type_logs_in()` and see the same pattern `type logs in` in
`#[when("type logs in")]` diagnostics and in feature-step matching, and a
signature such as `#[given("I compare {x} with {x}")] fn compare(x: u32)` stops
receiving a spurious warning.

## Context and orientation

The shared crate is `crates/rstest-bdd-patterns`. It currently owns the lexer
(`src/pattern/lexer.rs`), placeholder parsing (`src/pattern/placeholder.rs`),
regex construction (`src/pattern/compiler.rs`), and the anchored regex entry
points `build_regex_from_pattern` and `compile_regex_from_pattern` in
`src/lib.rs`. Issue #1135 adds an `analyze_pattern` entry point and a
`PatternAnalysis` type that exposes an ordered occurrence list (name, hint and
source span), the occurrence count, and the distinct raw placeholder names.
This plan calls those "the ``#1135`` projection".

The macro frontend is `crates/rstest-bdd-macros`:

- `src/macros/mod.rs` (`determine_step_pattern`) decides when a pattern is
  inferred and owns the attribute literal.
- `src/utils/pattern/mod.rs` (`infer_pattern`, `normalize_param_name`,
  `ident_matches_normalized`) currently owns inference and the underscore rule;
  after #1135 it no longer owns a placeholder parser.
- `src/codegen/wrapper/args/` is the signature classifier: `extract.rs`
  orchestrates `classify_argument`, and the terminal classifier
  `classify/fixture_or_step.rs` claims placeholder names. Sibling classifiers
  handle DataTables, DocStrings, `#[step_args]` bundles
  (`classify/step_struct.rs`), harness context and typed harness extractors.
- `src/codegen/wrapper/args/mod.rs` contains a test-only duplicate of
  `normalize_param_name` guarded by `#[cfg(test)]`, used because some tests
  include the module by `#[path]`.
- `src/validation/parameters.rs` and `src/utils/fixtures.rs` apply the
  one-underscore rule to scenario Example headers and scenario fixtures.
- `src/utils/ident.rs` sanitizes generated scenario names; that logic is a
  different concern and stays untouched.

The language-server frontend is `crates/rstest-bdd-server`:

- `src/indexing/rust/mod.rs` (`parse_step_pattern`, `interpret_pattern_literal`,
  `infer_pattern`) indexes a step attribute into an `IndexedStepDefinition`.
- `src/indexing/rust/entry.rs` and `src/indexing/rust/params.rs` build the
  public Rust index and its parameter records.
- `src/indexing/registry.rs` compiles indexed definitions into
  `CompiledStepDefinition` entries.
- `src/handlers/text_document.rs`,
  `src/handlers/text_document/rust_index_result.rs`, and
  `src/handlers/deferred_replay.rs` carry index results through immediate and
  deferred saves into `ServerState` (`src/server.rs`).
- `src/handlers/diagnostics/placeholder.rs` computes the
  `placeholder-count-mismatch` warning today by re-lexing the pattern and
  counting occurrences against apparent step arguments.

The users' guide section "Inferred step patterns" documents inference, and the
language-server section on diagnostics documents `placeholder-count-mismatch` in
`docs/users-guide.md`. `docs/rstest-bdd-design.md` and
`docs/rstest-bdd-language-server-design.md` describe the frontends, and
`docs/developers-guide.md` has a "Macro implementation: fixture classification
and normalization" section.

## Constraints

- One pure spelling policy in `rstest-bdd-patterns` decides, from an identifier
  spelling and the decoded literal (`Option<&str>`), whether the pattern is
  explicit or inferred. Missing, empty literal text, and whitespace-only text
  infer; an explicit empty literal and any other explicit text are returned
  unchanged.
- Inference removes one leading `r#` and then replaces every underscore with a
  space. Raw-identifier handling, the single-leading-underscore comparison
  rule, and generated scenario-name sanitization stay distinct operations.
- Both frontends call the shared policy; the macro builds its inferred
  `LitStr` at the identifier span and keeps the original attribute literal
  otherwise. The server keeps the attribute span and derives its
  `pattern_inferred` flag from the result.
- The signature diagnostic keeps its code (`placeholder-count-mismatch`),
  severity (warning), and attribute range. It warns only when the index proves
  a binding is missing; it must not report a false mismatch for repeated named
  captures, explicit `#[from]` bindings, or a `#[step_args]` bundle.
- Shared interfaces contain no `syn` or LSP types and stay within the Rust 1.88
  workspace floor and the existing crate dependency graph.
- No code file exceeds 400 lines (`AGENTS.md`); each new module begins with a
  `//!` comment; assertions carry diagnostic messages; prose and comments use
  en-GB-oxendict spelling.
- Commit after each coherent step, gate each commit, and push after each
  commit. Checkpoint commits end their body with `[skip ci]`; milestone commits
  omit it so the full pull-request CI runs.
- Exclude this ExecPlan from any change-size budget.

## Tolerances (exception triggers)

- Scope: stop and escalate if the change outside this ExecPlan and tests
  exceeds 40 files or 1,200 net lines of code, or if it needs a new crate
  dependency.
- Interface: stop and escalate if a public item in `rstest-bdd-patterns`,
  `rstest-bdd`, or the server's public `indexing` module must change its
  signature or shape rather than gain a new additive item.
- Prerequisite: stop and escalate if #1135 cannot land the
  `analyze_pattern`/`PatternAnalysis` projection, or if its projection
  conflicts with the binding rules here.
- Proof tooling: stop and escalate if the pinned Kani or Verus tools cannot be
  installed or run by the repository's tooling.
- Iterations: stop and escalate if a gate still fails after three fix attempts
  for the same cause.

## Risks

- Concurrency with #1135: the prerequisite is being implemented in the session
  `c551fdad-799a-4dc6-8381-5b8e462537b6` on
  `issue-1135-replace-the-macro-placeholder-parser-with-the-shared-step-pattern-lexer-and-compiler`.
  Task 1 of this plan does not depend on it; Task 2 consumes its projection
  and must be rebased onto #1135 once it lands. If #1135 merges to `main`
  first, this branch rebases onto `main`.
- Server signature diagnostics become more conservative: a parameter whose
  binding the index cannot prove (a type-shaped extractor, an unrecognized
  attribute, or a missing type) suppresses a warning instead of risking a false
  positive. This is the deliberate compatibility choice recorded in the
  Decision log; the existing repeated-placeholder test expectation changes.
- Raw-identifier inference changes the server's recorded pattern for functions
  such as `fn r#type_logs_in()`. That is the targeted user-visible fix.
- Capturing private parameter evidence in the registry must not alter the
  public `CompiledStepDefinition` or `IndexedStepDefinition` shapes. It is
  stored in a private map keyed by source file alongside the compiled entries
  and retired with them.

## Progress

- [x] 2026-12-30: recorded the requirement, orientation, and plan.
- [x] 2026-12-31: M1 implemented: `step_pattern` module (`Spelling`,
      `spell_step_pattern`, `infer_step_pattern`, `compare_key`, `keys_match`)
      added to `rstest-bdd-patterns`; macro `determine_step_pattern`,
      `utils/pattern`, and the classifier's underscore rule now delegate to
      it; the server indexer's `parse_step_pattern` delegates to it; the
      test-only `normalize_param_name` duplicate in `args/mod.rs` is removed;
      docs updated. `cargo test -p rstest-bdd-patterns` (111 lib, 3 + 18
      integration, 28 doctest) and `cargo test -p rstest-bdd-macros --lib`
      (951 + 4 new) pass; spelling gate passes.
- [x] 2026-12-31: rebased onto prerequisite #1135 (`0efb4aa5c`, shared
      `CompiledPattern` projection and proof bridge); resolved the conflict in
      the server's `placeholder.rs` by keeping #1135's projection and applying
      `compare_key` to placeholder names. `cargo check` for the three crates
      passes; rebased commit `faf8d6e9f` pushed.
- [x] 2026-12-31: M2 and M3 implemented: shared `rstest_bdd_patterns::binding`
      module (`ParameterRole`, `ParameterFacts`, `PatternBinding`,
      `derive_bindings`, `arity_check`, `requested_placeholder`) consuming the
      #1135 `CompiledPattern` projection; macro terminal classifier consults
      `requested_placeholder`; server indexer collects private
      `StepParameterEvidence` per step and the registry keeps it in a private
      side map keyed by file; `placeholder-count-mismatch` now derives binding
      facts through the shared module and warns only on a provable shortfall
      with complete evidence. Existing `placeholder.rs` name/role counting is
      removed. Server placeholder tests updated (`repeated_placeholder_name`
      now quiet; new bundle, `#[from]`, reserved-name and incomplete-evidence
      cases).
- [x] 2026-12-31: Kani harness
      `crates/rstest-bdd-patterns/tests/kani/binding.rs`
      with four harnesses, all `VERIFICATION:- SUCCESSFUL` (standalone
      `kani` 0.68.0, run one harness at a time):
      `explicit_empty_stays_explicit`,
      `compare_key_removes_at_most_one_underscore`,
      `excluded_role_cannot_consume_a_placeholder`, and
      `named_capture_uses_the_shared_comparison_key`. Bounds: names from an
      8-entry identifier table (`param`, `_param`, `__param`, `___param`, `_`,
      `__`, `a`, `_a`), literals from a 7-entry table (`None`, `""`, `" "`,
      `"\t"`, `"x"`, `" a "`, `"   "`), unwind 20. The harness found and fixed
      `parameter_requests_placeholder` normalizing explicit `#[from(name)]`
      names.
- [x] 2026-12-31: server evidence classifier aligned with the macro's pipeline
      order (extractors with `#[from]` opt-outs and reserved-key references,
      `#[step_args]`, `#[harness_context]`, DataTable/DocString, terminal
      stage); type-shape helpers split into `evidence/type_shape.rs`; unit
      table extended to 23 classification cases.
- [x] 2026-12-31: proptest oracle in `binding/oracle.rs` +
      `binding/oracle_props.rs` comparing `derive_bindings` with an independent
      decision walk over generated placeholders, underscore runs, roles and
      explicit names.
- [x] 2026-12-31: differential pairing fixture added:
      `crates/rstest-bdd-server/tests/fixtures/step_pattern_pairing.rs` is
      included with `#[path]` by `crates/rstest-bdd/tests/step_pattern_pairing.rs`
      (real macro expansion, runtime registration, and scenario execution) and
      indexed by `crates/rstest-bdd-server/tests/step_pattern_pairing.rs`; both
      compare against the same independent registration table. No #1116
      differential fixture branch is merged onto this branch, so the fixture is
      new rather than reused.
- [x] 2026-12-31: documentation updated: `docs/developers-guide.md`
      (binding-facts ownership, five registry maps including
      `evidence_by_file`), `docs/rstest-bdd-design.md` (`binding` module),
      `docs/rstest-bdd-language-server-design.md`, `docs/users-guide.md`,
      `crates/rstest-bdd-patterns/README.md`, and `docs/CHANGELOG.md`.
- [x] 2026-12-31: focused verification passed: patterns binding tests (35,
      including the oracle proptest), macro argument tests (`args` 262,
      `args_oracle` 234), macro classify fixtures (193 plus 3 naming cases),
      server placeholder diagnostics (10), server pairing (2) and runtime
      pairing (2 scenarios). A server registry defect found while testing was
      fixed: when every pattern in a file fails to compile, the evidence side
      map now still records the file's evidence so lookups stay parallel.
- [x] 2026-12-31: both-adapter proptests added:
      `crates/rstest-bdd-macros/tests/args_oracle.rs` drives the real
      `extract_args` pipeline over generated positional signatures and compares
      placeholder claims with the decision table; `evidence/role_props.rs`
      compares `StepParameterEvidence::classify` and the indexed
      `derive_bindings` + `arity_check` outcome with the role table.
- [x] 2026-12-31: rebased onto the updated #1135 tip `1ab533a99` (which added
      the kernel Clippy fixes) and force-pushed. `make check-fmt`,
      `make lint` and `make typecheck` pass on the branch; `make test` was
      started but the nested-fixture preparation stage (trybuild compile
      fixtures) was killed by the 2-hour background limit on a contended host,
      and `make prepare-nested-fixtures` is being resumed in stages.
- [x] 2027-01-01: detached `make prepare-nested-fixtures` finished all 7
      preparation tests (`EXIT_PREP=0`) and the first full `make test` pass
      reported one failure:
      `rstest-bdd-patterns::pattern_props projection_matches_grammar_oracle`
      (`UnmatchedBrace('{'), Literal(""), UnmatchedBrace('{')`). The generator's
      `separate_raw_braces` looked only at the immediately preceding segment, so
      an empty `Literal("")` between two raw-brace segments broke the adjacency
      check and rendered `{{`, which the production lexer reads as an escaped
      literal `{`. Upstream #1135 later fixed the same generator by dropping
      empty literals (`1e20d614a`); the rebase onto that tip keeps the upstream
      fix and keeps the new regression seed in
      `pattern_props.proptest-regressions`.
- [x] 2027-01-01: the full workspace nextest run also exposed two
      proptest-generator defects in the new adapter tests, both fixed:
      `role_props.rs` generated `#[from(do)]`, and `syn` rejects reserved
      words as identifiers, so the classifier correctly marked the signature
      unprovable while the table expected a role; the generator now prefixes
      explicit names with `arg_`. `args_oracle.rs` generated a raw lower-case
      base that could be a keyword for `syn::parse_str::<Ident>`, so the base
      is filtered to a non-keyword identifier. `step_macros_compile`
      (trybuild) failed only because the checkout was based on the older
      #1135 tip that lacked the reviewed stderr snapshots
      (`9856482b3`); the branch was rebased onto the current #1135 tip
      `8efd15aab`, which also carries upstream fixes to `pattern_props.rs`,
      `characterization.rs`, the Verus bridge scripts and the docs. The rebase
      kept the upstream versions of those overlapping files and kept all #1136
      changes; the branch diff against `8efd15aab` is now 53 files.
- [x] 2027-01-01: post-rebase `make check-fmt` (after formatting the filtered
      strategy and the single-line placeholder predicate, and rewrapping the
      merged guide paragraphs), `make lint` and `make typecheck` all pass on
      `87c2d7a23`.
- [x] 2027-01-01: `make test` passes on the rebased tree (`25ad7632f`):
      7/7 nested-fixture preparation tests, workspace nextest 4584 passed and
      22 skipped, doctests, the `--no-default-features` leg (1309 passed),
      fixture lockfiles and pytest. `make verus` (43 verified),
      `make verus-step-pattern` (69 verified), `make verus-negative`
      (controls rejected with matched regions) and `make verus-trust-audit`
      (9 files, 0 trusted items) pass. `make public-api` passes when given
      `--timeout 7200` (the default 900s child bound timed out behind the
      compile queue on the contended host); the recorded harness (1168 items)
      and patterns (1152 items) surfaces match, and `rstest-bdd` matches.
- [x] 2027-01-01: CodeRabbit and CodeScene review fixes committed as
      `9330d85d0` and pushed. The local `coderabbit review --agent --committed
      --base-commit 8efd15aab` pass reported 0 findings across 22 files, and
      the CodeScene duplicate-base check passed on the head. Fixes included:
      expected-failure and diagnostic messages on the new assertions; the
      binding test helpers returning `Result` instead of panicking outside a
      test body; the macro oracle requiring acceptance exactly when the shared
      rule expects a binding; the macro span tests parsing one source string
      so literal and identifier spans differ; the runtime pairing test using
      distinct source-line identity and running all three scenario indices;
      the Kani harness calling the production `allocate` rule with the
      excluded parameter and a named-capture control; the crate-wide
      `#![allow(dead_code)]` replaced with item-scoped expectations; and
      flattening of `oracle.rs`, `evidence.rs`, `type_shape.rs` and the Rust
      index-result argument grouping. The binding derivation moved to
      `binding/derive.rs` and its property tests to `binding/props.rs` so the
      Kani harness loads the production rule without the regex engine and all
      files stay under 400 lines.
- [x] 2027-01-01: post-fix focused tests passed: patterns (157 lib + 46
      doctests), macros lib (980), `args_oracle` (235), server lib (315),
      server pairing (1) and runtime pairing (4: one registration and three
      scenarios). `make check-fmt`, `make lint`, `make typecheck`,
      `make markdownlint` and `make -B spelling` passed on `9330d85d0`.
- [x] 2027-01-01: Kani binding harness re-run on the harness calling production
      `allocate`: `explicit_empty_stays_explicit` 1099 checks (0 failed),
      `compare_key_removes_at_most_one_underscore` 200 checks (0 failed),
      `excluded_role_cannot_consume_a_placeholder` 1065 checks (0 failed),
      `named_capture_uses_the_shared_comparison_key` 171 checks (0 failed).
      The compare-key harness was rewritten bytewise because its original
      `String` construction exceeded CBMC memory on a contended host.
- [x] 2027-01-01: the branch was rebased onto the updated #1135 tip
      `c2c28243a`; the single conflict in `rstest-bdd-patterns/src/lib.rs`
      was resolved by keeping the upstream crate-root docs alongside this
      branch's `binding`, `step_pattern` modules and re-exports. Focused tests
      passed again after the rebase (patterns, macros lib, `args_oracle`,
      server lib, server pairing, runtime pairing).
- [x] 2027-01-02: post-rebase full `make test` on `1b875e783` (log
      `/tmp/rebase-fulltest.out`) passed 7/7 nested-fixture preparation
      (7347 s), the workspace nextest leg (4605 passed, 22 skipped, 10377 s)
      and workspace doctests. The `--no-default-features` preparation passed
      (3/3) and its timed leg passed 1276 tests, but
      `rstest-bdd::trybuild_macros::runner::step_macros_compile` hit the
      configured 120-minute `profile.local` hang detector while the shared
      compile queue held 80-150 waiting requests; 34 tests of the same
      binary were cancelled and the remaining legs did not run. The
      remaining legs were run separately and passed:
      `make check-fixture-lockfiles` (9 lockfiles up to date) and
      `pytest scripts/tests` (1175 passed). The trybuild binary was rerun
      under `profile.local` with only its period raised to 240 minutes
      (`/tmp/nextest-local-240.toml`, log
      `/tmp/rebase-nodefault-trybuild.out`) and passed all 132 tests
      (`step_macros_compile` at 9530 s), so the leg is fully covered; this is
      host compile-queue contention, not a test failure, and the same test
      passed in the workspace leg at 6535 s.
- [x] 2027-01-02: `make nixie` passed on the rebased branch.
- [x] 2027-01-02: the #1134 evidence note was posted as
      [issue comment 8305127495](https://github.com/leynos/rstest-bdd/issues/1134#issuecomment-8305127495),
      recording the owners, migrated callers, corrected editor behaviour,
      proof and model-checking bounds, mutation dispositions, post-rebase
      gates and the outstanding evidence-classifier mutation claim.
- [x] 2027-01-02: local `coderabbit review --agent --committed` on the
      rebased head `e4b829d49` reported eight findings (one trivial, the rest
      minor) over 56 files. Seven were repaired: the `rstest-bdd-patterns`
      README no longer enumerates the binding API; the empty-literal wording
      in `step_pattern.rs` and the developers' guide is consistent; the
      server evidence adapter records an explicit `#[from(name)]` override on
      a reserved `datatable`/`docstring` identifier and marks a malformed
      `#[from]` incomplete, with unit, proptest and macro/server integration
      coverage; the `args_oracle` and `role_props` proptests now generate
      matching and deliberately non-matching placeholders, including literal
      `datatable`/`docstring` names, and assert every derived allocation.
      The remaining module-level `#[expect(dead_code)]` finding in
      `args_oracle.rs` was left as is because it matches the existing
      `args.rs` and `args_str_ref.rs` test-file pattern. Post-fix focused
      tests passed: server evidence 36, server lib 320, macros `args_oracle`
      235, macros `args` 264, `diagnostics_placeholder` 12, registry 9;
      `make check-fmt`, `make typecheck`, `make markdownlint`,
      `make -B spelling`, the file-length check and `make lint` passed.
- [x] 2027-01-02: a second local CodeRabbit run on the two assertion-message
      findings reported 0 findings on the follow-up head; the hosted CodeScene
      check then flagged `role_props.rs` for `String Heavy Function Arguments`
      (the expected walk passed placeholder slices as `&[String]`). The generated
      placeholders are now a `Placeholders` newtype with `contains`, `find`,
      `names` and `push_distinct`, restoring CodeScene 10.0 on the file.
- [ ] Milestone M4 remaining: draft PR readiness and merge after the #1135
      base lands. PR #1165 (base #1135) is owned by its own session, is ready
      but DIRTY against `origin/main`, and its formal CodeRabbit review
      request is queued at comenq `46481815` (about 30 hours ETA). Head
      `3ea59322d` has CodeScene green; a Lody automation wait
      (`026cb4be-ff4b-4d64-80e8-92d6aaba5b42`, key `wait-1135-base-pr1165`)
      resumes this session when PR #1165 merges or changes head, so this is a
      bounded external dependency rather than an impasse in #1136.

### Milestone M1 detail

End state: `rstest-bdd-patterns` exposes one pure spelling policy for pattern
inference and one single-leading-underscore comparison rule. Both frontends
call them; `rstest-bdd-macros/src/utils/pattern/mod.rs` no longer owns
`infer_pattern` or `normalize_param_name`, and `rstest-bdd-server`'s indexer no
longer owns `infer_pattern` or `interpret_pattern_literal`. The macro passes
the original `LitStr` through when the result is explicit and builds a `LitStr`
at the identifier span when it is inferred. The server stores the inferred
pattern and derives `pattern_inferred` from the result. The test-only duplicate
of `normalize_param_name` in `args/mod.rs` is removed and the
`#[path]`-included test crates point at the shared crate.

The shared spelling API:

- `rstest_bdd_patterns::step_pattern::{Spelling, spell_step_pattern}`:
  `spell_step_pattern(ident: &str, literal: Option<&str>) -> Spelling` where
  `Spelling` is `Inferred(String)` or `Explicit(String)`.
- `rstest_bdd_patterns::step_pattern::{infer_step_pattern, compare_key, keys_match}`:
  `infer_step_pattern(ident: &str) -> String` removes one leading `r#` and
  replaces every underscore with a space; `compare_key(name: &str) -> &str`
  removes at most one leading underscore;
  `keys_match(left: &str, right: &str) -> bool` compares the keys.

Acceptance for M1:
`cargo test -p rstest-bdd-patterns -p rstest-bdd-macros -p rstest-bdd-server`,
`make check-fmt`, `make lint`, and `make typecheck` pass; the `proptest`
spelling table and comparison table pass; a raw identifier such as
`r#type_logs_in` yields `type logs in` from both the macro (real `#[when]`
expansion) and the server indexer (whose recorded `pattern_inferred` is true);
the servers' repeated-placeholder warning remains as a recorded baseline until
M3.

## Surprises & discoveries

- 2026-12-31: Kani cannot construct a symbolic `String`, and CBMC only models
      `memcmp` well at long lengths; string equality on symbolic short strings
      was either treated as unequal or timed out. The harness therefore uses a
      fixed identifier/literal table and byte-level comparison helpers, and
      proves the pure predicates and `step_pattern` spelling decision rather
      than `derive_bindings` with dynamic `Vec<String>` claims.
- 2026-12-31: `keys_match("__param", "_param")` is false because
  `compare_key("__param")` is `_param` while `compare_key("_param")` is
  `param`; the keys are not symmetric in leading underscores. The first test
  written expected true and failed, which pinned the exact rule: the comparison
  key removes at most one underscore from **each** side, once. The server's
  `placeholder-count-mismatch` diagnostic also keys placeholder names through
  `compare_key`, so `{_param}` and `_param` match while `{param}` and `__param`
  do not.

- 2026-12-31: public-API recording refreshed. `make update-public-api` added 596
      items to `tools/public-api/rstest-bdd-patterns.api` (the `binding` module
      and `step_pattern::Spelling`), with no removals; the `rstest-bdd` and
      harness recordings were unchanged. Committed as `dc21fe392`.
- 2026-12-31: focused `cargo-mutants` over the shared binding module
      (`crates/rstest-bdd-patterns/src/binding*`, package `rstest-bdd-patterns`,
      lib tests, in-place): first run 35 mutants, 21 caught, 7 missed, 7
      unviable. The 7 misses were all missing assertions, not code defects:
      `has_duplicate_claims` (both boolean replacements), `has_bundle_conflicts`
      (both), `bound_parameter_count` (0 and 1), and `arity_check`'s `||`
      replacement. Added property assertions in `binding/oracle_props.rs`
      covering all four predicates, the independent `arity_check` expectation
      (with the oracle's duplicate unbound names deduplicated to match the
      distinct-name contract), and a `requested_placeholder` property with
      excluded and absent-key cases. Re-run: 35 mutants, 28 caught, 7 unviable,
      0 missed (`/tmp/mutants-binding-1136-r2.out`). The unviable survivors are
      signature replacements on `BindingFacts::allocations`, `allocation`,
      `parameter_count`, `unbound_placeholders`, `all_placeholders_claimed`,
      `has_bundle`, `requested_placeholder` return variants, `allocate`,
      `allocate_named`, `derive_bindings`, `pattern_binding`, and equal
      replacements that the type system rejects (published API returns
      `impl Iterator`, `Option<&Allocation>`, `&[String]`, `usize`, `bool`,
      `Option<String>`, `ArityCheck`, `Allocation`, `BindingFacts`). Recorded
      in `/tmp/mutants-binding-1136.out` and `-r2.out`.
- 2026-12-31: focused `cargo-mutants` over the macro terminal classifier
      (`crates/rstest-bdd-macros/src/codegen/wrapper/args/classify/fixture_or_step.rs`,
      lib tests filtered to `classify`): 16 mutants, 11 caught, 4 unviable, 1
      missed. The miss weakened `if from_attr_err.is_none() && !duplicate` to
      `||` in `parse_from_attribute`, which lets a duplicate followed by a
      malformed `#[from]` surface the malformed-attribute error instead of the
      duplicate error. Added the `duplicate_before_malformed` table row in
      `classify/tests/validation.rs` (195 classify tests pass) and committed as
      `afa82f2c9`. The existing duplicate cases (`#[from(a)] #[from(b)]`,
      `#[from] #[from]`) and malformed name-value case pass both guards because
      the second attribute is well-formed in the duplicate cases; the new row is
      the discriminating case. Pre-existing code outside this issue's diff
      (`parse_from_attribute` is unchanged from #1135) still accounts for the
      mutation's origin, but the test is cheap and guards the behaviour.

- 2026-12-31: focused `cargo-mutants` over the server placeholder diagnostic
      (`crates/rstest-bdd-server/src/handlers/diagnostics/placeholder.rs`,
      `-- --test diagnostics_placeholder`): 6 mutants, all 6 caught, 0
      survived (`/tmp/mutants-server-1136-r2.out`). The first attempt used a
      180s build timeout and timed out in the baseline because the compile
      queue outlasted the bound; re-running with 300s test / 5400s build
      timeouts and a filtered test target completed.
- 2026-12-31: the targeted `cargo-mutants` run over the server evidence
      classifier stages (`evidence.rs`: `classify_argument`, `marked_stage`,
      `gherkin_argument_stage`, `terminal_stage`, `extractor_stage`,
      `from_attribute`; 47 mutants) was started and stopped after two mutants
      took 50 minutes: each server-crate rebuild waits behind the shared
      compile queue (capacity 4, tens of requests waiting), making the run
      impractical on this host. Compensating evidence: the role decision table
      in `evidence/tests.rs` (23 cases covering extractor opt-outs, malformed
      markers, conflicts, reserved names, lifetimes, unsized and borrowed
      types), the `server_evidence_matches_the_role_decision_table` and
      `indexed_step_evidence_agrees_with_the_role_table` proptests in
      `evidence/role_props.rs`, the shared `binding` mutation run, and the
      `placeholder.rs` mutation run. The evidence-classifier mutation run
      remains an outstanding claim for a less contended host or CI.

## Decision log

- D1: `rstest-bdd-patterns` is the production owner of both the spelling
  policy and the binding facts because both frontends already depend on it and
  #1135 places the ordered and distinct placeholder views there.
- D2: Explicit empty literals stay explicit; only missing, empty and
  whitespace-only inputs infer. This matches the macro's current contract.
- D3: The server signature diagnostic warns only on a proven missing binding.
  The compiler is authoritative, and a source index cannot establish trait
  constants or struct field mappings in general.

## Conformance basis

- Issue #1136 acceptance criteria and verification section.
- NIH reduction tracker #1134: acceptance criteria for each workstream
  (characterize callers, one owner per invariant, `proptest` against an
  independent oracle, focused `cargo-mutants`, Verus or Kani with stated
  bounds).
- `AGENTS.md`: code style, documentation maintenance, verification selection,
  and commit rules.
- `docs/testing-strategy.md`: property tests and `cargo-mutants` negative
  controls.

## Execution log: M4 alignment

1. The branch was rebased onto the rewritten #1135 tip `e897468c0` (dropping
   the superseded `0efb4aa5c`) with
   `git rebase --onto origin/issue-1135 0efb4aa5c`. Only `docs/CHANGELOG.md`
   conflicted, both entries were kept, and the force-with-lease push moved the
   remote branch to `7fc64c258`.
2. `make update-public-api` recorded the new `binding` module in
   `tools/public-api/rstest-bdd-patterns.api` (`dc21fe392`).
3. Focused `cargo-mutants` over the shared `binding` module and the macro
   terminal classifier decided all survivors (`9ca04d6a7`, `afa82f2c9`).

## Verification plan

- The spelling policy: `proptest` over identifier spelling, explicit pattern
  presence, and leading-underscore runs compared to an independent oracle
  table; named `rstest` cases for `param`, `_param`, `__param`, and
  underscore-prefixed placeholders.
- The binding facts: `proptest` over parameter-role combinations including
  repeated names, missing metadata, and raw keywords, compared to an ordered
  decision-table oracle.
- The pure inference and classification decisions: Kani harnesses bounded over
  short UTF-8 strings and small parameter/occurrence counts, with the bounds
  recorded here once written; Verus if the kernel is small and stable enough.
- The adapters: `syn` and `rustc` behaviour in real fixtures (`trybuild_macros`,
  `inferred_step_patterns`, `inferred_pattern`), plus server indexing and
  diagnostic tests.
- Mutation checks: focused `cargo-mutants` over the new shared modules and the
  migrated adapter functions, with each survivor's disposition recorded.

## Outcomes & retrospective

- Implemented the shared spelling policy (`Spelling`, `spell_step_pattern`,
  `infer_step_pattern`, `compare_key`, `keys_match`) and the shared
  binding-facts derivation (`ParameterRole`, `ParameterFacts`, `PatternBinding`,
  `derive_bindings`, `arity_check`, `requested_placeholder`) in
  `rstest-bdd-patterns`; both the proc macros and the language server now
  consume them, with the macro preserving its source-span contract and the
  server's raw-identifier inference and signature diagnostic corrected.
- Verified with oracle-backed proptests, both-adapter proptests, real
  expansion fixtures, focused `cargo-mutants` runs, Verus proofs (unchanged
  kernel, 43 + 69 verified), four manually run Kani harnesses, and the
  repository's full gates. Remaining outstanding items are the evidence note on
  #1134 and the merge, which wait on the prerequisite #1135 branch.
- Lessons: Kani's CBMC reaches a heap cliff on `String`/`Vec` bookkeeping, so
  pure-rule harnesses must call per-parameter production functions with
  concrete inputs rather than the full `derive_bindings` entry point; the full
  path stays covered by the oracle proptest. CodeScene's duplicate-base check
  uses per-file health on files changed relative to the base, so a refactor
  that moves code into a new module must also keep the old file's function
  arguments free of string-heavy signatures.

## Revision note

- 2027-01-01: recorded the review-fix commit, the Kani re-run, the rebase
  onto #1135 `c2c28243a`, and the remaining M4 evidence/merge items.
- 2027-01-02: recorded the post-rebase full `make test` result, the separate
  lockfile and pytest legs, the trybuild rerun under an extended local period,
  and the passing `make nixie` gate; M4 now only waits on the #1134 evidence
  note and the merge behind #1135.
- 2027-01-02: recorded the post-rebase local CodeRabbit review, the seven
  repaired findings and their post-fix gate results; M4 waits only on the
  #1135 base landing and the merge.
