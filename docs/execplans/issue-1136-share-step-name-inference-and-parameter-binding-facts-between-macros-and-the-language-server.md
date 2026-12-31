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
  favour of the inferred name (missing argument, empty `()`, or a string literal
  of whitespace only) and that an explicit empty literal `""` is preserved.
- The macro's signature classifier and the server's
  `placeholder-count-mismatch` diagnostic both compare pattern placeholder names
  with Rust parameter names by stripping at most one leading underscore, but
  each owns its own copy of that rule.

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
- `src/handlers/text_document.rs`, `src/handlers/text_document/rust_index_result.rs`,
  and `src/handlers/deferred_replay.rs` carry index results through immediate
  and deferred saves into `ServerState` (`src/server.rs`).
- `src/handlers/diagnostics/placeholder.rs` computes the
  `placeholder-count-mismatch` warning today by re-lexing the pattern and
  counting occurrences against apparent step arguments.

The users' guide section "Inferred step patterns" documents inference, and the
language-server section on diagnostics documents `placeholder-count-mismatch`
in `docs/users-guide.md`. `docs/rstest-bdd-design.md` and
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
  commit. Checkpoint commits end their body with `[skip ci]`; milestone
  commits omit it so the full pull-request CI runs.
- Exclude this ExecPlan from any change-size budget.

## Tolerances (exception triggers)

- Scope: stop and escalate if the change outside this ExecPlan and tests
  exceeds 40 files or 1,200 net lines of code, or if it needs a new crate
  dependency.
- Interface: stop and escalate if a public item in `rstest-bdd-patterns`,
  `rstest-bdd`, or the server's public `indexing` module must change its
  signature or shape rather than gain a new additive item.
- Prerequisite: stop and escalate if #1135 cannot land the
  `analyze_pattern`/`PatternAnalysis` projection, or if its projection conflicts
  with the binding rules here.
- Proof tooling: stop and escalate if the pinned Kani or Verus tools cannot be
  installed or run by the repository's tooling.
- Iterations: stop and escalate if a gate still fails after three fix attempts
  for the same cause.

## Risks

- Concurrency with #1135: the prerequisite is being implemented in the session
  `c551fdad-799a-4dc6-8381-5b8e462537b6` on
  `issue-1135-replace-the-macro-placeholder-parser-with-the-shared-step-pattern-lexer-and-compiler`.
  Task 1 of this plan does not depend on it; Task 2 consumes its projection and
  must be rebased onto #1135 once it lands. If #1135 merges to `main` first, this
  branch rebases onto `main`.
- Server signature diagnostics become more conservative: a parameter whose
  binding the index cannot prove (a type-shaped extractor, an unrecognized
  attribute, or a missing type) suppresses a warning instead of risking a
  false positive. This is the deliberate compatibility choice recorded in the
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
- [ ] Milestone M2: shared binding-facts derivation consuming the #1135
      projection, macro classifier and server registry migrated.
- [ ] Milestone M3: signature diagnostic rewritten to use binding evidence.
- [ ] Milestone M4: differential fixtures, properties, Kani proof, mutation
      checks, documentation, and #1134 evidence note.

### Milestone M1 detail

End state: `rstest-bdd-patterns` exposes one pure spelling policy for pattern
inference and one single-leading-underscore comparison rule. Both frontends call
them; `rstest-bdd-macros/src/utils/pattern/mod.rs` no longer owns `infer_pattern`
or `normalize_param_name`, and `rstest-bdd-server`'s indexer no longer owns
`infer_pattern` or `interpret_pattern_literal`. The macro passes the original
`LitStr` through when the result is explicit and builds a `LitStr` at the
identifier span when it is inferred. The server stores the inferred pattern and
derives `pattern_inferred` from the result. The test-only duplicate of
`normalize_param_name` in `args/mod.rs` is removed and the `#[path]`-included test
crates point at the shared crate.

The shared spelling API:

- `rstest_bdd_patterns::step_pattern::{Spelling, spell_step_pattern}`:
  `spell_step_pattern(ident: &str, literal: Option<&str>) -> Spelling` where
  `Spelling` is `Inferred(String)` or `Explicit(String)`.
- `rstest_bdd_patterns::step_pattern::{infer_step_pattern, compare_key, keys_match}`:
  `infer_step_pattern(ident: &str) -> String` removes one leading `r#` and
  replaces every underscore with a space; `compare_key(name: &str) -> &str`
  removes at most one leading underscore; `keys_match(left: &str, right: &str) -> bool`
  compares the keys.

Acceptance for M1: `cargo test -p rstest-bdd-patterns -p rstest-bdd-macros -p
rstest-bdd-server`, `make check-fmt`, `make lint`, and `make typecheck` pass;
the `proptest` spelling table and comparison table pass; a raw identifier such
as `r#type_logs_in` yields `type logs in` from both the macro (real
`#[when]` expansion) and the server indexer (whose recorded `pattern_inferred`
is true); the servers' repeated-placeholder warning remains as a recorded
baseline until M3.

## Surprises & discoveries

- 2026-12-31: `keys_match("__param", "_param")` is false because
  `compare_key("__param")` is `_param` while `compare_key("_param")` is
  `param`; the keys are not symmetric in leading underscores. The first test
  written expected true and failed, which pinned the exact rule: the
  comparison key removes at most one underscore from **each** side, once.
  The server's `placeholder-count-mismatch` diagnostic also keys placeholder
  names through `compare_key`, so `{_param}` and `_param` match while
  `{param}` and `__param` do not.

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

- (to be completed)
