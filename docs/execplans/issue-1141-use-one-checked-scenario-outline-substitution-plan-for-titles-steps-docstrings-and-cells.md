# Use one checked Scenario Outline substitution plan for titles, steps, DocStrings and cells

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-1141-use-one-checked-scenario-outline-substitution-plan-for-titles-steps-docstrings-and-cells`

Roadmap item: none; issue #1141 of the NIH reduction programme tracked by
issue #1134.

## Purpose / big picture

A Scenario Outline can put `<column>` tokens in its title, in step text, in a
step DocString, and in a data-table cell. Today those four fields are rendered
by two separate loops: one in `crates/rstest-bdd-macros/src/parsing/examples.rs`
(`render_display_name`, used for the scenario title) and one in
`crates/rstest-bdd-macros/src/codegen/scenario/helpers/steps.rs`
(`substitute_text`, used for step text, DocStrings and table cells). Both call
the shared declared-header matcher `find_outline_placeholders` from
`crates/rstest-bdd-patterns/src/outline.rs`, then each copies source slices and
row values itself. The two loops differ on a missing cell: the title path skips
it, and the step path panics. Each Examples row also re-discovers the same
matches for the same template text, and each rendered string is sized from the
template length rather than from the bytes it will actually emit.

After this change there is one production owner for turn-template-into-text:
a checked substitution plan in `rstest-bdd-macros` that discovers references
once per template, computes the emitted byte length with checked arithmetic
before reserving, splices each original gap and each owning row cell exactly
once, and returns a single contextual `Result` error when a row does not supply
a referenced cell. Titles, step text, DocStrings, and data-table cells all use
this one renderer. Row width is already enforced before rendering, so the
renderer's missing-cell error is a defensive, contextual invariant rather than
a routine failure.

What a user can observe is unchanged for valid input. A feature such as:

```gherkin
Scenario Outline: Accept the <plan> plan
  Given a <plan> order for <item>
  When the supplier adds a note:
    """
    <plan> <item>
    """
  Then the table records:
    | <plan> | <item> |
  Examples: basic
    | plan | item  |
    | pro  | apple |
```

still renders the title `Accept the pro plan` and substitutes `<plan>` and
`<item>` into the step, DocString, and cell. What changes is how many owners
implement that rule and how a defensive missing-cell association is reported: a
single diagnostic naming the field and the missing column, instead of one path
silently dropping the token and the other panicking. A cell value that itself
looks like `<plan>` stays verbatim, undeclared angle-bracket text stays literal,
longest match wins, and the first equal header owns a duplicate reference.

## Context and orientation

The repository is a Rust workspace. The relevant crates are:

- `crates/rstest-bdd-patterns/src/outline.rs`: the declared-header matcher
  `find_outline_placeholders`. It returns `OutlinePlaceholder` values
  (`range: Range<usize>`, `header_index: usize`) using longest-match and
  first-equal-header rules. Its contract is fixed by ADR-0038 and issue #1015,
  and must not be reopened.
- `crates/rstest-bdd-macros/src/parsing/examples.rs` and
  `parsing/examples/model.rs`: block-local lowering of `Examples:` blocks
  (`ExampleTable`, `ExampleBlock`, `BlockRow`). Each `BlockRow` carries its
  cells, case label, rendered display name, and ordinal. This model arrives from
  PR #1110 (block-local headers); this branch is based on it.
- `crates/rstest-bdd-macros/src/codegen/scenario/helpers/steps.rs`: step token
  processing, with `SubstitutionContext`, `substitute_text`,
  `substitute_table_placeholders`, and `substitute_step_content`.
- `crates/rstest-bdd-macros/src/codegen/scenario/outline.rs`: per-row step
  substitution (`substituted_outline_steps`) and outline assembly.
- `crates/rstest-bdd-macros/src/codegen/scenario/domain.rs`: thin newtype
  wrappers (`StepText`, `Docstring`, `ExampleHeaders`, `ExampleRow`) around
  strings and vectors.
- `crates/rstest-bdd-server/src/handlers/diagnostics/scenario_outline.rs`: the
  LSP's surplus-column diagnostic, which calls the shared matcher directly to
  decide which declared headers are referenced. Its surplus-column policy is
  deliberately distinct from choosing a value to emit.
- `docs/rstest-bdd-design.md` and `docs/users-guide.md`: the design notes and
  user-facing behaviour for outline substitution.
- `verus/harness_borrow/`: the existing production-linked Verus proof (one
  root). `Makefile` targets `verus`, `verus-negative`, and `verus-trust-audit`
  run the pinned Verus through `rust-prover-tools`.

The ExecPlan for the prerequisite block-local work is
`docs/execplans/issue-1012-support-block-local-headers-in-scenario-outline-examples.md`.

## Conformance basis

- Issue #1141 and its accepted Coding Plan.
- The NIH reduction programme tracker #1134 and its acceptance criteria.
- ADR-0038: undeclared angle-bracket text is literal; no missing-placeholder
  diagnostic is added for undeclared tokens.
- The merged `#1015` / PR `#1083` declared-header matcher semantics (longest
  match, first equal header, unknown literal text, single-pass replacement).
- The merged `#1012` / PR `#1110` block-local Examples model.
- `AGENTS.md`: 400-line file limit, module comments, assertion diagnostics,
  en-GB Oxford spelling, and the full commit gates.

## Constraints

- Do not reopen the `#1015` literal-markup implementation or change the
  declared-header matcher's matching rules.
- Preserve longest match, first equal header, unknown literal text, single-pass
  replacement, UTF-8 boundaries, and verbatim insertion of values that look
  like references. Never feed rendered output back into the matcher.
- Distinguish an absent DocString from a present empty body.
- Keep title, tags, source, row labels, and emitted steps associated after tag
  filtering.
- Enforce row width before rendering, and produce one contextual failure for an
  invalid row-cell association.
- Compute emitted byte length with checked arithmetic before reserving. Share
  a per-template match plan across rows with identical header bindings where
  beneficial, and avoid retaining a product of redundant match lists.
- Keep the LSP's surplus-column policy distinct from choosing a value to emit.
- Coordinate with #1013 (row tags), #1014 (titles), and #1017 (DocString
  attributes/decoding). Do not absorb their scope.
- Keep the Rust 1.88 workspace floor. No new dependencies.
- Keep the workspace's `rust-version` floor and existing public APIs; internal
  macro types may change together with their callers.
- Preserve all existing diagnostics except where this issue deliberately
  unifies a missing-cell failure.
- Files stay under 400 lines; tests live beside their owning modules.
- Completed ExecPlans are historical and are not retroactively edited.

## Tolerances (exception triggers)

- Scope: stop if the change needs a new public API, macro argument, report
  field, dependency, or changes outside the parsing, codegen, patterns,
  server-diagnostics, proof, and documentation paths listed above.
- Tests: stop if a required gate fails for an unrelated repository or host
  defect that cannot be corrected within this scope, and report the exact log.
- Size: stop if any changed Rust file exceeds the 400-line limit and cannot be
  split by cohesive responsibility within this scope.
- Time: there is no wall-clock limit, but a blocked compile-admission or
  infrastructure failure is reported rather than bypassed.
- Proof: stop if the ordered-splice fold cannot be stated against the shipped
  production function without an admission or a copied implementation; record
  the obstacle and compensating evidence instead of weakening the proof.
- Mutation: stop and record any surviving mutant that is not equivalent or
  deliberately out of scope.

## Risks

- Risk: property tests and the Verus proof could diverge from the shipped
  renderer if either reimplements it. Severity: high Likelihood: medium
  Mitigation: the property oracle is an independent simple interpreter of the
  original template, and the Verus proof imports the production kernel with
  `#[path]` as the harness-borrow proof does.
- Risk: a match plan shared across rows could be mis-keyed by header
  permutation and pick the wrong cell. Severity: high Likelihood: low
  Mitigation: key the plan by the exact header sequence (block binding) and
  cover reordered and extra-column blocks in the properties and unit tests.
- Risk: changing substitution could alter literal angle-bracket behaviour and
  reopen #1015. Severity: high Likelihood: low Mitigation: keep the matcher
  untouched and pin the existing #1015 fixtures.
- Risk: checked-length failure on a huge template or row could be untested.
  Severity: medium Likelihood: low Mitigation: cover the checked arithmetic with
  unit tests and a Kani bound at the counter boundary.
- Risk: compile-time and allocation regressions on large outlines. Severity:
  medium Likelihood: medium Mitigation: measure realistic and large outlines
  before and after and record the commands and results.

## Milestones

1. **Prerequisite integration.** Rebase the block-local Examples work onto
   current `main` and clear the outstanding review findings on the prerequisite
   model, so #1141 builds on a clean, current block-local representation.
2. **One checked renderer.** Introduce the single substitution plan/renderer in
   `rstest-bdd-macros`, route title rendering and step/DocString/cell
   substitution through it, enforce width before rendering, add the contextual
   missing-cell error, and delete the superseded loops.
3. **Verification.** `proptest` against an independent oracle, seeded Verus
   proof of the ordered-splice fold with negative controls, focused
   `cargo-mutants` evidence, both macro entry points and LSP coverage, and
   compile-time/allocation measurements.
4. **Documentation and delivery.** Update design/user docs, record evidence,
   run gates, push, obtain assessments and review, then merge when green.

## Progress

- [x] (2026-12-31) Rebased the block-local Examples commits onto `origin/main`
      (`17e4bbd2d`), resolving the `trybuild_macros.rs` catalogue move.
- [x] (2026-12-31) Cleared outstanding prerequisite review findings in the
      integrated tree (`67124cd41`).
- [x] (2026-12-31) Introduced the checked substitution plan
      (`parsing/outline_substitution.rs`) and routed titles, step text,
      DocStrings, and table cells through it; deleted `render_display_name`'s
      own loop, `substitute_text`/`substitute_table_placeholders`/
      `substitute_step_content` and the `StepText`/`Docstring`/
      `ExampleHeaders`/`ExampleRow` wrappers.
- [x] (2026-12-31) Split the checked substitution into a Verus-verified
      ordered-splice kernel (`parsing/outline_substitution/kernel.rs` and
      `kernel/fill.rs`): row-width acceptance, checked emitted length, checked
      capacity reservation, and the ordered splice loop. The plan's `render`
      now calls `kernel::render_active` and the superseded `splice`,
      `checked_length`, `value_for` helpers are deleted. 8 substitution tests
      pass.
- [x] (2026-12-31) Verus proof root `verus/outline_substitution/main.rs`
      verifies the production kernel and its child module (31 verified, 0
      errors): model `spec.rs`, lemmas `lemmas.rs`, non-vacuity witnesses
      `witnesses.rs`.
- [x] (2026-12-31) Registered `verus/outline_substitution/main.rs` as a second
      proof root (`VERUS_PROOF_FILES`, repeated `--proof-file`,
      `scripts/check_verus_kernel_bridge.py` outline checks, Makefile contract
      tests, `proofs.yml` paths) with two seeded negative controls
      (`negative/main_missing_cell.rs`, `negative/main_double_substitution.rs`);
      `make verus` (43 + 31 verified), `make verus-negative` (8 controls),
      `make verus-trust-audit` and the 37 Python bridge/contract tests pass.
- [x] (2026-12-31) `proptest` oracle extended with block-local header
      permutations, extra unused columns, XML-like markup, and an explicit
      emitted-byte-count check; both macro entry points and the LSP
      surplus-policy test pin reference-looking values and row association.
- [x] (2026-12-31) Test-only match-build counter and 500-row outline test
      prove one match list per template; large-outline (40x6 and 400x12)
      expansion test pins completion and per-row rendering.
- [ ] `cargo-mutants` evidence.
- [ ] Documentation updates and full gates.
- [ ] Push, assessments, review, merge.

## Surprises & discoveries

- The prerequisite PR #1110 was CI-green but stalled 18 commits behind `main`,
  with unresolved review threads and an idle session; current `main` also
  carries the Verus proof infrastructure that #1110's tree predates. Rebasing
  the prerequisite onto `main` inside this branch lets #1141 integrate on a
  current base with the proof tooling available.
- `main` relocated `run_passing_macro_tests` into
  `crates/rstest-bdd/tests/trybuild_macros/catalogues.rs`; the prerequisite's
  net change to the passing list was empty, so the rebase conflict reduced to
  dropping a duplicate function and keeping the five new compile-fail fixtures
  in `run_failing_macro_tests`.
- The host compile-admission pool is heavily contended (request queues of
  100+), so focused `cargo test` invocations take 1–3 minutes of queueing;
  gate work proceeds in resumable stages.
- `prover-tools verus analyse-log --expect-failure` requires exactly one
  located error in the named region, so each Verus negative control copies the
  kernel with a single seeded fault rather than reusing one kernel for both
  controls.

## Decision log

- Decision: base this branch on the rebased prerequisite rather than waiting
  for PR #1110 to merge. Rationale: #1141 explicitly depends on block-local
  Examples and on the Verus proof infrastructure that only current `main` has;
  integrating the prerequisite here keeps the substitution refactor against one
  current base. Date: 2026-12-31.
- Decision: keep the `rstest-bdd-patterns` matcher unchanged. Rationale: #1015's
  literal-markup semantics are fixed and issue #1141 reuses the matcher rather
  than reopening it. Date: 2026-12-31.

## Verification plan

- Invariant: each original gap of a template appears exactly once in the
  rendered output, in order, and each reference selects its owning row's cell.
  Method: `proptest` against an independent simple interpreter; Verus for
  unbounded length; Kani for maximal counter boundaries.
- Invariant: inserted material is never revisited (single-pass replacement).
  Method: `proptest` with reference-looking cell values; Verus lemma; negative
  control (double-substitution mutant).
- Invariant: accepted rendered size equals the emitted byte count, computed
  with checked arithmetic. Method: `proptest` comparing against the
  interpreter's length; Kani at counter boundaries.
- Invariant: row width is enforced before rendering and a missing cell yields
  one contextual error. Method: unit tests and a negative control.
- Invariant: title, tags, source, row labels, and emitted steps remain
  associated after tag filtering. Method: existing properties plus both macro
  entry points and an LSP test.
- Invariant: the LSP surplus-column policy stays distinct from emission.
  Method: focused LSP test.
- Method: `cargo-mutants` over the new renderer module with survivor
  dispositions.
- Method: compile-time and allocation measurements on realistic and large
  outlines, before and after, with recorded commands and results.

## Outcomes & retrospective

Pending. Evidence will be linked under #1134 by the authorised owner, with any
open claim recording its obstacle, compensating evidence, and follow-up.
