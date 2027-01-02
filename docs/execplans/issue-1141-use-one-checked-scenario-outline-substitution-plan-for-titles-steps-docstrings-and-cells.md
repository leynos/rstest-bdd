# Use one checked Scenario Outline substitution plan for titles, steps, DocStrings and cells

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-1141-use-one-checked-scenario-outline-substitution-plan-for-titles-steps-docstrings-and-cells`

Roadmap item: none; issue `#1141` of the NIH reduction programme tracked by
issue `#1134`.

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

After this change there is one production owner for turn-template-into-text: a
checked substitution plan in `rstest-bdd-macros` that discovers references once
per template, computes the emitted byte length with checked arithmetic before
reserving, splices each original gap and each owning row cell exactly once, and
returns a single contextual `Result` error when a row does not supply a
referenced cell. Titles, step text, DocStrings, and data-table cells all use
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
looks like `<plan>` stays verbatim, undeclared angle-bracket text stays
literal, longest match wins, and the first equal header owns a duplicate
reference.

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
  cells, case label, rendered display name, and ordinal. This model arrives
  from PR #1110 (block-local headers); this branch is based on it.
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
  Severity: medium Likelihood: low Mitigation: cover the checked arithmetic
  with unit tests and a Kani bound at the counter boundary.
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
      (After the 2027-01-01 rebase onto main, which added the DocString root,
      the counts are 43 + 19 + 32 verified and 12 controls.)
- [x] (2026-12-31) `proptest` oracle extended with block-local header
      permutations, extra unused columns, XML-like markup, and an explicit
      emitted-byte-count check; both macro entry points and the LSP
      surplus-policy test pin reference-looking values and row association.
- [x] (2026-12-31) Test-only match-build counter and 500-row outline test
      prove one match list per template; large-outline (40x6 and 400x12)
      expansion test pins completion and per-row rendering.
- [x] (2026-12-31) `cargo-mutants` evidence over the three production files
      (35 mutants): four survivors exposed missing refusal tests and were
      closed by commit `b81e3bda9`; the re-run caught all six re-tested
      mutants. Dispositions are recorded in Outcomes. Three `Default::default()`
      mutants that cannot be constructed remain unviable (no `Default` impl).
- [x] (2026-12-31) `make check-fmt` (Rust, fixture manifests, Ruff,
      `mdtablefix --check` over tracked and untracked Markdown) passed after
      rewrapping touched docs.
- [x] (2026-12-31) `make lint` passed: Clippy with `-D warnings` over every
      target, rustdoc, the Whitaker Dylint suite, Ruff, Pylint (including the
      400-line module budget), `df12_python_lints`, interrogate, ambrleaks, and
      the repository script checks. Fixing it required kernel list helpers
      (`scripts/verus_outline_bridge.py`, `scripts/tests/outline_bridge_fixtures.py`,
      `scripts/tests/verus_makefile_fixtures.py`) to keep three Python modules
      under the 400-line pylint budget after the outline proof landed.
- [x] (2026-12-31) `make typecheck` passed (cargo check with warnings denied
      and the Python type checks).
- [x] (2026-12-31) Hosted CodeScene check failed on the first pushed head
      (`c52e22af3`): two critical findings (`process_outline_steps` nested
      complexity depth 4, `shared_plan_builds_...` two nested conditional
      bumps) and nine advisory findings. Local `cs delta origin/main`
      reproduced them. Repairs: `render_field` and `process_outline_steps` now
      take a `RowView` (cells + one-based row) and render tables through
      `render_outline_table`; `SubstitutionPlan::render` takes `RowView`;
      `shared_plan_builds_...` delegates row rendering to a `LargeOutline`
      helper; `naive_render` splits out `longest_match`; the bridge script's
      contract check splits into `_render_active_attributes`,
      `_require_unconditional_contract`, `_declared_path`, and
      `_declaration_body` (module mean complexity 3.92 below the 4.0
      threshold). The verified loops (`emitted_length`, `fill_output`, and the
      three negative-control copies) carry dated `@codescene` directives
      following the `harness_borrow` precedent: their invariants live on the
      loop and cannot move into a helper without restating the whole invariant
      as that helper's contract. `cs delta origin/main --error-on-warnings`
      now exits 0 with no findings.
- [x] (2026-12-31) `make verus` (43 + 31 verified, 0 errors),
      `make verus-negative` (8 controls), and `make verus-trust-audit` pass.
      (After the 2027-01-01 rebase onto main: 43 + 19 + 32 verified and 12
      controls.)
      The clippy fix in `332ecb7d7` that replaced `as_bytes().len()` with
      `.len()` broke the Verus proof (Verus reads `str::len()` as character
      count, not UTF-8 bytes); restored `as_bytes().len()` with item-scoped
      `clippy::needless_as_bytes` expectations and the proof holds again.
- [x] (2026-12-31) `make lint` passed on the rebased tree (`61206a0ad` plus
      this repair): Clippy, rustdoc, Whitaker, Ruff, Pylint (10.00/10 both
      configurations), `df12_python_lints`, interrogate (100.0%), ambrleaks,
      and every repository script check. Pylint had one new
      `docstring-extraneous-exception` finding on `_require_outline_contract`
      because its docstring named `BridgeError` while the two attribute checks
      it delegates to raise it; the docstring now names those helpers, and
      `make lint-python` passed at 10.00/10.
- [x] (2027-01-01) `make markdownlint` passed (spelling gate plus
      markdownlint-cli2 over 208 files). The spelling gate required Oxford
      `-ize` spellings in the bridge helper name and comments, the property
      module comment, and this plan.
- [x] (2027-01-01) `make test` passed on `a83670623` (`TEST_EXIT=0`): both
      nextest passes (4167 passed / 22 skipped with all features; 1313 passed /
      11 skipped for `rstest-bdd --no-default-features`), workspace doctests,
      fixture lockfiles, and pytest (1150 passed). The first two full runs
      exposed two new `scenarios!` tests in `outline_results.rs`
      (`bulk_renders_outline_values_without_rescanning_them`,
      `large_outline_expands_within_a_bounded_time`) that assert rendered tokens
      but never registered their step patterns under `compile-time-validation`;
      `--all-features` enables that feature, so validation emitted a
      missing-step `compile_error` instead of tokens. They passed under default
      features. Commit `a83670623` registers the patterns behind the same
      `cfg(feature = "compile-time-validation")` guard and `serial` attribute
      the sibling scenario tests use, and clears the registry afterwards. The
      intervening runs also failed only on host compile-admission queueing
      (the `profile.local` global and `step_macros_compile` timeouts); the
      passing run used the repository's opt-in `DEEP_QUEUE_PREPARE=1`.
- [x] (2027-01-01) Re-ran the gates on the repaired tree: `make check-fmt`
      passed after targeted formatting and `mdtablefix` rewrapping of this
      plan; `make lint` passed (Clippy with the `Cow::into_owned` and
      `map_or_else` repairs, a `substituted_block_steps` helper for the
      Whitaker bumpy-road finding, rustdoc, Whitaker, Ruff, Pylint 10.00/10,
      `df12_python_lints`, interrogate 100.0%, ambrleaks, script checks);
      `make typecheck` passed; focused suites (35 validation and step-token
      tests, 20 outline substitution tests) passed.
- [x] (2027-01-01) Addressed the completeness assessment findings on
      `dd40ffbcd`: clamped the raw table slice end so a surplus cell on a final
      row without a trailing newline is still validated (red before the fix,
      green after; `validation/examples/tests.rs` and
      `parsing/feature/examples_validation_tests.rs`); removed the quadratic
      row lookup in `codegen/scenario/outline.rs` by iterating rows with their
      index; replaced the generic width error with one contextual message
      naming the field, block, line, row, and missing referenced column
      (`width_message`, `SubstitutionFailure { message }`); restated the
      plan-instance requirement as one plan per rendering phase per Examples
      block (see Decision log); and removed per-row key allocations from
      `SubstitutionPlan::register`. The refusal and diagnostic tests moved to
      `parsing/outline_substitution_refusal_tests.rs` to keep both files under
      400 lines.
- [x] (2027-01-01) Addressed the proof assessment boundaries on
      `dd40ffbcd`: the bridge check now compares the `new_output` twins
      (`scripts/verus_outline_reservation.py`, three new refusal tests);
      `SubstitutionPlan::render` refuses a slot paired with a different
      template; `kernel::checked_next` carries a Verus `ensures` contract and
      the `usize::MAX` boundary tests exercise both its overflow and underflow
      branches; the double-substitution negative control now appends only for
      a cell beginning with `<`; and `docs/developers-guide.md` records the
      allocation and refusal boundaries. `make verus` (43 + 19 + 32 verified,
      0 errors), `make verus-negative` (12 controls matched) and
      `make verus-trust-audit` pass.
- [x] (2027-01-01) Addressed the second-round assessment findings on
      `4c011d96b`: the hosted CodeScene failure (advisory `Complex Method` and
      `Overall Code Complexity` in `scripts/verus_outline_reservation.py`, and
      `Code Duplication` in `validation/examples/tests.rs`) was cleared by
      splitting `_partition_twins` into `_has_attribute`, `_matches_ghost_contract`,
      `_has_ghost_contract`, `_is_allowed_cfg`, `_cfg_branches`, and the new
      `_partition_twins`, and by folding the two truncated-row tests into one
      loop; local `cs check` reports 10.00 for both. `SubstitutionPlan::render`
      now checks template identity before the inert borrow, with the
      `inert_slot_refuses_a_different_template_before_borrowing` test, and
      `outline_width_failure_names_the_failing_step_field` proves distinct
      diagnostics for step text, `DocString`, and table cell (field names
      `step N text`, `step N DocString`, and `step N table cell (row R, column C)`
      in `helpers/steps.rs`). `outline_substitution_field_properties.rs` adds
      `filtered_outline_fields_match_oracle_and_byte_counts`: it builds a
      title, 1-2 steps with optional `DocString` and tables, filters two tagged
      blocks, and compares every rendered literal and byte count with the
      independent interpreter. The ExecPlan's overflow claim is corrected to
      "conservative refusal"; the negative controls' docstrings now state that
      they are sensitivity controls, not literal second scans or missing-cell
      renders; the kernel `describe` overflow text now names outline
      substitution; and the measurement probe details and commands are
      recorded. A nested `HashMap` slot index was tried and reverted after a
      many-field measurement (100x20 and 400x20, 111 fields) showed no time
      advantage and more allocations.
- [x] (2027-01-01) Gates on the second-round repair tree (uncommitted on
      `4c011d96b`): `make check-fmt` (252 files formatted, 209 Markdown
      unchanged), `make lint` (Clippy, rustdoc, Whitaker, Ruff, Pylint,
      `df12_python_lints`, interrogate, ambrleaks, script checks),
      `make typecheck`, `make markdownlint` (spelling + markdownlint 0 errors),
      `make verus` (43 + 19 + 32 verified, 0 errors), `make verus-negative`
      (12 controls matched), `make verus-trust-audit` (0 trusted items),
      `cargo test -p rstest-bdd-macros --lib --all-features` (1059 passed,
      including 22 `outline_substitution` tests), bridge pytest 7 passed, and
      `step_macros_compile` passed under the pinned toolchain (5364 s). The
      first `step_macros_compile` run (6229 s) failed only on two UI snapshots
      whose expected compiler diagnostics differ between rustc 1.102 and the
      pinned nightly-2026-12-03; the pinned run passes them unchanged. `cs
      check` 10.00 on each changed file and `cs delta --error-on-warnings` exit
      0.
- [x] (2027-01-01) Addressed the third-round assessment follow-ups on
      `1a717b972`: corrected the many-field scaling claim (row variation at
      111 fields does not bound field-count scaling), stated the compile-time
      claim's scope (token expansion, not end-to-end `rustc`), appended the
      probe and interposer sources, made the inert-slot test assert the
      `Cow::Borrowed` variant, corrected the negative-control summary in
      `verus/outline_substitution/main.rs`, and recorded the second focused
      `cargo-mutants` pass (15 mutants: 13 caught, 2 unviable, 0 missed).
- [x] (2027-01-02) Rebased onto `origin/main` (`c3295a4c2`, which merged
      #1139/#1160's parse-once feature loader and `kernel_bridge_source`
      helpers) to clear the PR's conflict. Resolutions: `FeatureEntry` is
      behind `Arc` so `outline_results.rs` reads `&feature.feature`; the
      outline bridge helpers call main's two-view `attached_attributes`;
      `VERUS_PROOF_FILES` and the Makefile contract now cover three roots
      (`harness_borrow`, `docstring_location`, `outline_substitution`); the
      literal-shielding tests share `outline_bridge_fixtures`. Post-rebase
      local checks: `make verus` (43 + 19 + 32 verified, 0 errors),
      `make verus-negative` (12 controls), `make verus-trust-audit`, 62 bridge
      pytest tests, macros lib 1075 passed, `make check-fmt`, `make
      markdownlint`, `make lint-whitaker`, `make typecheck`. The first
      `make lint` after the rebase failed only on Whitaker's
      `module_max_lines` for two test modules this branch pushed over 400
      lines (`parsing/feature/tests.rs` and `macros/scenarios/tests.rs`); the
      tag-filter test moved into `examples_validation_tests.rs` and the
      empty-expansion test into `tests/empty_expansion.rs`, both below the
      budget. The appendix probe now uses `fresh_args` and explicit
      `eprintln!` arguments, and was compiled while wired in.
- [x] (2027-01-02) Full `DEEP_QUEUE_PREPARE=1 make test` on the rebased tree
      (`/tmp/issue1141/gate-test-rebased.out`, `REV_START 686067455`,
      `REV_END b4bbea0e2`): the preparation pass (8 tests) passed; the timed
      `local` pass ran 4474 tests, reporting 4368 passed, 23 skipped, and one
      timeout: `rstest-bdd::trybuild_macros runner::step_macros_compile` was
      terminated at the `profile.local` 120-minute compile-test budget
      (7200.009 s) while its nested `cargo` waited on a compile-admission queue
      of 400+ requests; 105 tests queued behind it in the serialized
      `cargo-spawning` group were not run. The same test passed in 5063.774 s
      on `a83670623` and in 4821.643 s in the no-default-features pass, and the
      hosted `build-test` lanes are green on this head (`b4bbea0e2`). The test
      is re-run in isolation on the same tree to record its outcome.
- [x] (2027-01-02) Hosted CI on `b4bbea0e2` is green: `build-test` (linux
      default features, windows default features, windows
      strict-compile-time-validation), `lint`, `published-gpui`,
      `MSRV (1.88.0)`, `MSRV (1.89.0)`, `Verus proofs`, `changes`, and
      `CodeScene Code Health Review (main)`. The PR is `MERGEABLE`/`CLEAN`.
      `cs delta c3295a4c2 b4bbea0e2 --error-on-warnings` exits 0 locally.
- [x] (2027-01-02) Staged completion of the remaining `make test` legs on the
      rebased tree after the full run's single compile-queue timeout:
      - `step_macros_compile` in isolation (`profile.local`, default features):
        passed at 6997.695 s (`/tmp/issue1141/gate-test-rebased-stage2.out`,
        `REV_START b4bbea0e2`); the remaining 437 tests of the
        `cargo-spawning` group (preparations, helper tests, CLI/prelude/etc.)
        passed 437/437.
      - Workspace doctests: `cargo test --doc --offline --workspace
        --all-features` passed (`DOCTEST_EXIT=0`).
      - `-p rstest-bdd --no-default-features`: preparation 3/3 passed; the
        timed pass ran 1286/1321 before `step_macros_compile` timed out again
        at the 7200 s `profile.local` budget under host contention
        (`NEXTEST_NO_DEFAULT_EXIT=100`); the remaining 1320 no-default tests
        all passed 1320/1320 (`NODEFAULT_REST_EXIT=0`); and
        `step_macros_compile` run with the CI command `cargo test --offline
        -p rstest-bdd --all-targets --no-default-features --test trybuild_macros
        -- --exact runner::step_macros_compile` passed in 4767.6 s
        (`EXIT=0`, `/tmp/issue1141/gate-nodflt-stepmacros-cargo-test.out`).
      - `make check-fixture-lockfiles` passed; `uv run pytest scripts/tests`
        passed (`PYTEST_EXIT=0`).
      The hosted Linux `build-test` lane on `b4bbea0e2` also ran "Test without
      default features (Linux)" successfully. Every `make test` leg therefore
      has a passing local result; the only non-zero outcomes were the two
      compile-queue timeouts at nextest's local 120-minute compile-test budget,
      each of which passed when re-run outside that contention window.
- [x] (2027-01-02) Second rebase onto `origin/main` `2165c66b0` (the three
      commits #1173 source admission, #1186 sccache key, #1185 fixture warm),
      which had made the PR conflict again. The branch now has 38 commits over
      `2165c66b0`. Conflicts resolved: `parsing/feature/mod.rs` (main's
      `parse_feature_source` regained the DocString rewrite body; the raw
      Examples span validation now runs inside it for both the unchanged and
      rewritten branches), `proofs.yml` (main's `source/kernel.rs` paths plus
      the outline `parsing/outline_substitution*` paths), `Makefile`
      (`VERUS_OUTLINE_PROOF_FILE` folded into `VERUS_EXTRA_PROOF_FILES` beside
      `source_admission`; four roots in `VERUS_PROOF_FILES`; 16 negative
      controls), `tools/verus/README.md` and `docs/developers-guide.md`
      (four-root wording and layout), and `scripts/tests/test_verus_makefile_contract.py`
      + `verus_makefile_fixtures.py` (four roots in `PROOF_ROOT_FILES`). Post-
      second-rebase local checks: `cargo check -p rstest-bdd-macros
      --all-targets --all-features` passed; `parsing::feature` 110 passed /
      1 ignored; `outline_substitution` 22 passed; the three bridge checkers
      exit 0; the seven bridge/Makefile-contract pytest files give 70 passed;
      `make verus` 43 + 19 + 28 + 32 verified, 0 errors; `make verus-negative`
      16 controls; `make verus-trust-audit` 0 trusted items.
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
  100+), so focused `cargo test` invocations take 1–3 minutes of queueing; gate
  work proceeds in resumable stages.
- `prover-tools verus analyse-log --expect-failure` requires exactly one
  located error in the named region, so each Verus negative control copies the
  kernel with a single seeded fault rather than reusing one kernel for both
  controls.
- The first `cargo-mutants` pass ran under the crate's `-D warnings` flags, so
  19 of 35 mutants were "unviable" only because the replacement left an unused
  binding. Re-running those with `--cap-lints true` and `--in-place` turned
  them into real tests and exposed four genuine survivors (`context` with both
  replacement values, `diagnostic`, and `accept_row` returning `Ok(())`).
  Because the plan's width gate already accepts every row that reaches the
  kernel, only a directly-registered reversed reference reaches
  `emitted_length`'s refusal; the test-only `push_active_for_test` helper
  supplies that fixture.
- `gherkin` 0.16.0 appends a newline before parsing a source that lacks one, so
  the final table's span can end one byte past the raw source.
  `SourceText::slice` returned `None`, and the raw validator treated that as
  valid, silently bypassing the surplus-cell check for a final row with no
  trailing newline. Clamping the end to the source length fixes it.
- Measuring with a counting global allocator inside the `rstest-bdd-macros`
  library test binary under-reported allocations: `String::from("hello")` and
  `Vec` growth showed zero calls while `Box::new` showed one, because the
  proc-macro test binary links `libstd` dynamically and part of the runtime
  bypasses the test crate's allocator shim. The recorded figures therefore come
  from an `LD_PRELOAD` interposer that counts the C allocator calls `malloc`,
  `calloc`, `realloc`, and `memalign`, exposed to the probe as
  `malloc_probe_reset`/`malloc_probe_read`.
- The probe's `scenarios!` expansion allocates roughly 8–9 allocations per byte
  of generated output (about 37 MB for a 400x12 outline); that cost is
  dominated by `proc_macro2` token and `quote!` work, so the substitution
  plan's own share is a few percent. See Outcomes for the interleaved figures.
- Verus has no specification for `str::contains`, `str::starts_with` or
  `str::len` (character count, not bytes). The double-substitution control
  therefore reads `cell.as_bytes()` and compares the first byte with `b'<'`.

## Decision log

- Decision: base this branch on the rebased prerequisite rather than waiting
  for PR #1110 to merge. Rationale: #1141 explicitly depends on block-local
  Examples and on the Verus proof infrastructure that only current `main` has;
  integrating the prerequisite here keeps the substitution refactor against one
  current base. Date: 2026-12-31.
- Decision: keep the `rstest-bdd-patterns` matcher unchanged. Rationale: #1015's
  literal-markup semantics are fixed and issue #1141 reuses the matcher rather
  than reopening it. Date: 2026-12-31.
- Decision: accept the three `Default::default()` mutants for `for_block`,
  `for_headers`, and `register` as unviable. Rationale: none of the three
  targets implements `Default`, so the mutant does not compile and is not a
  behaviour claim. Date: 2026-12-31.
- Decision: keep one plan per rendering phase per Examples block rather than one
  plan instance shared between title lowering and step codegen. Rationale:
  titles are rendered during lowering (`parsing/examples.rs`) and steps during
  codegen (`codegen/scenario/outline.rs`); the lowered `ExampleTable` retains
  rendered titles, not the templates that produced them, so one live plan for
  both phases would require either keeping every title's match list in the
  lowered model or re-matching titles during codegen. Both phases use the same
  `SubstitutionPlan`/`TemplateSpec`/`register`/`render` surface, the same
  declared-header matcher, the same one-width-check-per-field render and the
  same ordered-splice kernel, so the shared *operation* is one while each phase
  owns its own per-block plan. This revises the "one plan instance per block
  for all fields" wording in the Coding Plan to "one substitution operation,
  with a per-block plan per rendering phase", and the issue criterion "share a
  per-template match plan across rows with identical header bindings" is met
  within each phase. Date: 2027-01-01.
- Decision: keep `String::with_capacity(capacity)` in the shipped `new_output`
  and `String::new()` with an empty-buffer contract in the ghost twin, and
  check the pair mechanically in the bridge script. Rationale: Verus has no
  allocator model, and `try_reserve_exact` would add an error path that the
  postcondition does not model and that no feasible input can trigger on the
  shipped platforms; the pair check closes the correspondence gap the proof
  assessment raised. Date: 2027-01-01.
- Decision: return `Cow<str>` from `SubstitutionPlan::render`, borrowing the
  source for inert templates and owning only spliced output. Rationale: removes
  one allocation per unreferenced field per row without changing callers' owned
  outputs (`into_owned`). Date: 2027-01-01.
- Decision: keep the borrowed linear scan in `SubstitutionPlan::register`
  instead of a nested `HashMap` index. Rationale: registration runs once per
  row per field; measured on 100x20 and 400x20 outlines with 111 distinct
  fields per row, the hash index allocated about two extra calls per distinct
  slot (20 calls at 7 slots, 33 at 13, and 232 at 111) and showed no consistent
  time advantage in three interleaved rounds, while adding a second map and key
  clones for new slots. The scan compares borrowed slices and allocates
  nothing; the measured many-field figures are recorded in Outcomes. Date:
  2027-01-01.
- Decision: record the kernel refusal path (`Err(_) => true`) as an explicit
  proof boundary. Rationale: `checked_next` now has an `ensures` contract for
  its `Ok` result and the `usize::MAX` boundary tests pin both refusal
  branches. An intermediate sum that overflows refuses conservatively; it does
  not prove that the final mathematical length is unrepresentable, because a
  later replacement could reduce the running total. The refusal is sound (it
  never accepts an unrepresentable render) though not proved complete. Date:
  2027-01-01.

## Verification plan

- Invariant: each original gap of a template appears exactly once in the
  rendered output, in order, and each reference selects its owning row's cell.
  Method: `proptest` against an independent simple interpreter
  (`outline_substitution_properties.rs`, `plan_matches_naive_interpreter` and
  `block_local_permutations_and_unused_columns_match_oracle`); Verus
  (`lemma_full_out_len`, `lemma_finish`) for unbounded length. Kani is not
  wired in this repository (no pin, Make target, or `#[cfg(kani)]` convention),
  so the "if helpful" Kani suggestion is recorded as an obstacle below.
- Invariant: inserted material is never revisited (single-pass replacement).
  Method: `proptest` with reference-looking cell values; both macro entry points
  (`bulk_renders_outline_values_without_rescanning_them`,
  `filtered_outline_ties_title_and_steps_to_the_surviving_row`); Verus; and the
  `negative/main_double_substitution.rs` control. That control appends one `!`
  after a cell beginning with `<`; it is a sensitivity control for extra
  inserted output, not a literal second placeholder scan.
- Invariant: accepted rendered size equals the emitted byte count, computed
  with checked arithmetic. Method: `proptest` comparing against the
  interpreter's length; `filtered_outline_fields_match_oracle_and_byte_counts`
  checking the actual title, step text, `DocString`, and table cells after tag
  filtering; `rendered_buffer_reserves_exactly_the_accepted_length_once`
  pinning the reserved capacity; Verus `lemma_full_out_len`.
- Invariant: row width is enforced before rendering and a missing cell yields
  one contextual error. Method:
  `absent_row_renders_a_width_error_naming_the_field`,
  `outline_width_failure_names_the_failing_step_field`,
  `kernel_rejects_a_reversed_reference_range`, `kernel_describes_each_refusal`,
  and the `negative/main_missing_cell.rs` control. That control changes
  `accept_row` so its postcondition fails; it is a sensitivity control for the
  width predicate and does not itself render a missing cell as empty text.
- Invariant: title, tags, source, row labels, and emitted steps remain
  associated after tag filtering. Method: existing
  `retained_row_payloads_stay_aligned` property,
  `filtered_outline_fields_match_oracle_and_byte_counts`, both macro entry
  points, and `filtered_outline_ties_title_and_steps_to_the_surviving_row`.
- Invariant: the LSP surplus-column policy stays distinct from emission.
  Method: `surplus_policy_is_distinct_from_the_value_emitted`.
- Method: `cargo-mutants` over the new renderer module with survivor
  dispositions (results recorded in Outcomes).
- Method: compile-time and allocation measurements on realistic and large
  outlines: the test-only `match_list_builds` counter, the 500-row outline
  test, the 40x6 / 400x12 expansion test, and one-off before/after figures
  taken with an `LD_PRELOAD` malloc interposer on the same tree and the
  prerequisite baseline (recorded in Outcomes).

## Outcomes & retrospective

The single production owner is `SubstitutionPlan` in
`crates/rstest-bdd-macros/src/parsing/outline_substitution.rs`, executing the
Verus-verified ordered-splice kernel `outline_substitution/kernel.rs` (with
`kernel/fill.rs`). Migrated callers: `parsing/examples.rs`
(`render_display_name` for titles), `codegen/scenario/helpers/steps.rs`
(`process_outline_steps` for step text, DocStrings and table cells), and
`codegen/scenario/outline.rs` (`substituted_outline_steps`, one plan per
Examples block). Superseded implementations removed: the old `substitute_text` /
`substitute_table_placeholders` / `substitute_step_content` loop, the
`StepText`/`Docstring`/`ExampleHeaders`/ `ExampleRow` newtypes
(`codegen/scenario/domain.rs` deleted), and the old `render_display_name` loop.

Verification evidence (all on this branch):

- `cargo test -p rstest-bdd-macros --lib outline_substitution`: 22 passed
  (unit + property + refusal/diagnostic tests, after the 2027-01-01 repairs,
  including `inert_slot_refuses_a_different_template_before_borrowing` and
  `filtered_outline_fields_match_oracle_and_byte_counts`). The full lib run
  under `--all-features` passed 1059 tests on the second-round repair tree.
- `cargo test -p rstest-bdd-macros --lib bulk_renders_outline` and
  `filtered_outline_ties_title`: passed.
- `cargo test -p rstest-bdd-server --test diagnostics_scenario_outline surplus_policy`:
  1 passed.
- `cargo test -p rstest-bdd-macros --lib large_outline_expands`: passed; the
  40x6 and 400x12 expansions together ran in 0.20 s in the reported test time.
- `make verus` (after the second rebase onto `2165c66b0`: 43 + 19 + 28 + 32
  verified across the `harness_borrow`, `docstring_location`,
  `source_admission` and `outline_substitution` roots, 0 errors),
  `make verus-negative` (16 controls matched), `make verus-trust-audit` (0
  trusted items in every audited root). Before the second rebase the counts
  were 43 + 19 + 32 with 12 controls.
- Python bridge/contract tests: 37 passed at the earlier head; the outline
  bridge file now holds 7 tests, all passing. After the 2027-01-01 rebase the
  bridge, literal-shielding, DocString-bridge, source-admission-bridge, and
  Makefile-contract files together hold 70 tests after the second rebase, all
  passing.
- `cargo-mutants` (27.1.0) over
  `parsing/outline_substitution.rs`, `outline_substitution/kernel.rs`, and
  `outline_substitution/kernel/fill.rs`, `--lib outline_substitution`: 35
  mutants. First pass (crate's `-D warnings`): 14 caught, 19 unviable, 1
  timeout, 1 missed (the `#[cfg(verus_keep_ghost)]` ghost `new_output`). The 19
  unviable were re-run with `--cap-lints true`: 12 caught, 4 missed (`context`
  ×2, `diagnostic`, `accept_row -> Ok(())`), 3 still unviable
  (`Default::default()` on types without `Default`). Commit `b81e3bda9` added
  tests for the four, and the re-run caught all 6 covered mutants (including
  both `accept_row` operators). The single remaining timeout (`index += 1` ->
  `*= 1`, an infinite loop that fails nine tests) is non-equivalent and
  detected. Dispositions: 1 equivalent ghost, 3 non-compiling (no `Default`), 1
  detected-timeout, and the rest caught.
- A second focused `cargo-mutants` pass over the lines changed by the
  2027-01-01 repairs (`--in-diff`, `--cap-lints true`, `--in-place`,
  `--package rstest-bdd-macros -- --all-features --lib`, output under
  `/tmp/issue1141/mutants2-out/`) tested 15 mutants in 27 minutes: 13 caught, 0
  missed, 0 timeout, and 2 unviable. The unviable pair are `Default::default()`
  replacements for `SubstitutionPlan::register` and `process_outline_steps`,
  whose return types have no `Default` implementation, the same non-compiling
  disposition as the first pass. The baseline run passed before mutation and
  the three production files were checksum-verified after the script restored
  them from Git.

Recorded assumptions and bounds:

- The Verus proof assumes the matcher (`find_outline_placeholders`) produced
  ordered, in-bounds references on UTF-8 boundaries with header indices inside
  the declared columns; `render_active`'s row-width check establishes each
  referenced header selects an owning cell. `find_outline_placeholders` is
  trusted as the shared matcher (out of scope, #1015).
- `new_output` is the one place the ghost and shipped bodies differ:
  `String::with_capacity(capacity)` versus `String::new()`, because Verus has
  no specification for the allocator; the capacity contract is pinned by
  `rendered_buffer_reserves_exactly_the_accepted_length_once` instead.
- Kani was considered for maximal counter boundaries and not used: the
  repository has no Kani pin, Make target, or `#[cfg(kani)]` harness convention
  (installed locally: Kani 0.68.0 / CBMC 6.11.0). The unbounded Verus proof
  covers the counter invariants, and `checked_sub`/`checked_add` are exercised
  by the kernel code; a Kani harness is a repository-wide wiring follow-up.
- The large-outline time bound (60 s) is deliberately generous to tolerate a
  contended host; the test's purpose is completion and per-row correctness, not
  a precise timing gate.
- `cargo-mutants` was run in-place against the workspace target tree on a
  contended host; the three production files were backed up and
  checksum-compared before and after each pass, and no other gate ran during a
  mutation pass.
- Kani was not wired in; the Verus proof and mutant evidence carry the
  counter/boundary obligations.

Compile-time and allocation evidence:

- Method: one-off probe, not committed. The probe lives at
  `crates/rstest-bdd-macros/src/macros/scenarios/tests/perf_probe.rs`, wired
  temporarily with `#[path = "tests/perf_probe.rs"] mod perf_probe;` in
  `crates/rstest-bdd-macros/src/macros/scenarios/tests.rs`. It defines
  `large_outline_feature(rows, steps)` (40x6 and 400x12) and
  `many_field_outline_feature(rows, steps, table_cells)` (100x20 and 400x20
  with 4 table cells). Each test writes a fresh feature through `write_feature`
  and warms up once, then runs seven iterations. Each iteration writes a fresh
  feature file (`fresh_args`), so the parse cache never serves a hit and no
  cache-clearing hook is needed, resets the interposer, times
  `expand_scenarios_tokens(scenarios_args(path))` with `Instant` around token
  expansion (excluding the final `to_string()`), and reads allocation calls and
  requested bytes immediately after expansion. Medians of the seven sorted
  samples are reported. The figures in this plan were measured on the
  pre-rebase tree with the equivalent `clear_feature_cache()` call; after the
  2027-01-01 rebase main removed that test hook, so the appendix's `fresh_args`
  helper is the equivalent way to run the probe on the current tree.
- Scope of the compile-time claim: the timed interval is the macro's token
  expansion (`expand_scenarios_tokens`), which is the substitution plan's
  contribution to compile time; end-to-end `rustc` compilation of the emitted
  tokens was not timed, and the allocation counts cover the same expansion
  interval. The figures therefore compare the phase this change modifies rather
  than total crate build time.
- Generator detail: the 40x6 and 400x12 feature has title
  `render <plan> for <item>`, steps `step {i} uses <plan> and <item>`, headers
  `plan | item | count`, and rows `plan{i} | item{i} | {i}`. The many-field
  feature has title `many <plan> for <item>` and 20 steps: even steps carry a
  `DocString` (`doc {i} for <count> and <item>`), odd steps carry a 2-row x
  4-column data table (`cell {i}.{r}.{c} <item>`), and the rows and headers
  match the large outline. That gives 111 distinct templates per block (title,
  20 step texts, 10 docstrings, and 80 table cells) and 111 distinct field
  names per row.
- Interposer: a small C library compiled from `count.c` into `count.so` with
  `cc -shared -fPIC -O2 -ldl`, both under `/tmp/issue1141/malloc-probe/`. It
  exports `malloc_probe_reset` and `malloc_probe_read` and intercepts `malloc`,
  `calloc`, `realloc`, and `memalign` through `dlsym(RTLD_NEXT, ...)`, counting
  calls and requested bytes in atomics. The probe resolves the two exported
  functions with `dlsym(RTLD_DEFAULT, ...)`.
- Command, run in each worktree from the repository root:

  ```sh
  LD_PRELOAD=/tmp/issue1141/malloc-probe/count.so \
    RUSTFLAGS="-D warnings -Zthreads=8 -Clink-arg=-fuse-ld=mold" \
    cargo test -p rstest-bdd-macros --lib measure_ -- \
    --nocapture --test-threads=1
  ```

  Baseline is the prerequisite-only commit `c9f947808`; head is this branch.
  Three interleaved base/head rounds ran on the same host.
- 40x6: base medians 9.14 ms (rounds 8.48, 9.14, 12.38 ms), 22,055 allocation
  calls, 2,490,470 bytes; head 21,491 calls, 2,482,335 bytes. Difference: 564
  fewer calls, 8,135 fewer bytes. The three interleaved rounds were on the
  earlier head (`4c011d96b`) and gave head median 8.57 ms (8.47, 8.57, 9.00
  ms); the final tree, whose field names are more specific, measured 10.50 ms
  in a single contended-host run and added 7,230 bytes over that earlier head.
- 400x12: base medians 133.8 ms (130.2, 133.8, 160.4 ms), 340,745 calls,
  37,245,167 bytes; head 328,200 calls, 36,805,305 bytes. Difference: 12,545
  fewer calls, 439,862 fewer bytes. The earlier head's interleaved median was
  126.5 ms (125.2, 126.5, 146.0 ms); the final tree measured 131.4 ms in a
  single contended-host run.
- The saved allocations are nearly linear: the 40x6 plan registers 1 title and
  6 step texts (7 templates) against 40 rows x 7 fields, and the 400x12 plan 13
  templates against 400 rows x 13 fields; the baseline re-ran the matcher and
  grew a fresh `Vec` per row per field, while the plan retains one match list
  per template. Most remaining allocations are `proc_macro2` tokens and
  `quote!` output, which neither tree changes.
- Many-field outline (100 rows and 400 rows, 20 steps, 111 distinct templates
  and fields per row): base at `c9f947808` used 255,870 calls and 25,064,898
  bytes at 100 rows and 1,039,509 calls and 99,684,638 bytes at 400 rows; the
  final tree uses 252,322 calls and 24,718,962 bytes, and 993,661 calls and
  97,006,202 bytes. That is 3,548 and 45,848 fewer calls (345,936 and 2,678,436
  fewer bytes). Three interleaved base/head timing rounds were dominated by
  host noise (head rounds included 288 ms and 726 ms outliers), so only the
  deterministic allocation counts are claimed; a final-tree probe run measured
  90.9 ms at 100 rows and 384.6 ms at 400 rows. Varying rows at a fixed 111
  fields multiplies allocation calls by 3.94 for a 4x row increase; the
  measurements do not establish a general scaling bound in the number of
  distinct fields, where `register` still performs a linear slot scan.
- The earlier per-row key allocation in `register` (two `String`s per row per
  field) was removed after the first probe showed it cancelled the matcher
  saving at 40x6; the figures above are from the current tree. A nested
  `HashMap` index replacing the borrowed linear scan was tried and reverted:
  three interleaved hash-versus-linear rounds gave 40x6 21,511 versus 21,491
  calls, 400x12 328,233 versus 328,200 calls, 100x20 252,554 versus 252,322
  calls, and 400x20 993,893 versus 993,661 calls. The extra calls scale with
  the number of distinct slots (7, 13, 111, 111), not with the row count: the
  index clones each field name and allocates its nested maps. Median times hash
  versus linear were 40x6 9.25 ms versus 10.49 ms, 400x12 155.4 ms versus 137.5
  ms, 100x20 100.7 ms versus 97.8 ms, and 400x20 440.5 ms versus 425.2 ms; the
  linear 40x6 sample included a round with an unrelated compile running, and
  the scans over at most 111 short slices showed no consistent time advantage
  for hashing. The borrowed scan keeps the simpler code and the lower call
  count. The retained tree therefore has 21,491 calls (40x6), 328,200 (400x12),
  252,322 (100x20), and 993,661 (400x20) on the same host under the same probe.

Evidence is linked under #1134 by the authorized owner; any open claim records
its obstacle, compensating evidence, and follow-up.

## Appendix: measurement probe source

The one-off probe and interposer were not committed to the branch. The sources
are preserved here so the figures can be reproduced. The probe was copied to
`crates/rstest-bdd-macros/src/macros/scenarios/tests/perf_probe.rs` and wired
with `#[path = "tests/perf_probe.rs"] mod perf_probe;` in
`crates/rstest-bdd-macros/src/macros/scenarios/tests.rs`; the two `eprintln!`
calls below pass explicit positional arguments because Rust does not capture
implicit named arguments from a `concat!`-generated format string. The probe
compiles as written on the rebased tree (checked with
`cargo test -p rstest-bdd-macros --lib --offline --no-run` while wired in).

`/tmp/issue1141/malloc-probe/count.c`:

```c
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdlib.h>

static void *(*real_malloc)(size_t);
static void *(*real_calloc)(size_t, size_t);
static void *(*real_realloc)(void *, size_t);
static void *(*real_memalign)(size_t, size_t);
static atomic_ulong alloc_count;
static atomic_ulong alloc_bytes;

static void resolve(void) {
    if (real_malloc) return;
    real_malloc = dlsym(RTLD_NEXT, "malloc");
    real_calloc = dlsym(RTLD_NEXT, "calloc");
    real_realloc = dlsym(RTLD_NEXT, "realloc");
    real_memalign = dlsym(RTLD_NEXT, "memalign");
}

void malloc_probe_reset(void) {
    atomic_store(&alloc_count, 0);
    atomic_store(&alloc_bytes, 0);
}

void malloc_probe_read(unsigned long *calls, unsigned long *bytes) {
    *calls = atomic_load(&alloc_count);
    *bytes = atomic_load(&alloc_bytes);
}

void *malloc(size_t size) {
    resolve();
    atomic_fetch_add(&alloc_count, 1);
    atomic_fetch_add(&alloc_bytes, size);
    return real_malloc(size);
}

void *calloc(size_t n, size_t size) {
    resolve();
    atomic_fetch_add(&alloc_count, 1);
    atomic_fetch_add(&alloc_bytes, n * size);
    return real_calloc(n, size);
}

void *realloc(void *ptr, size_t size) {
    resolve();
    atomic_fetch_add(&alloc_count, 1);
    atomic_fetch_add(&alloc_bytes, size);
    return real_realloc(ptr, size);
}

void *memalign(size_t align, size_t size) {
    resolve();
    atomic_fetch_add(&alloc_count, 1);
    atomic_fetch_add(&alloc_bytes, size);
    return real_memalign(align, size);
}
```

`crates/rstest-bdd-macros/src/macros/scenarios/tests/perf_probe.rs`:

```rust
//! Temporary Scenario Outline expansion measurement probe (not committed).
#![allow(unsafe_code)]

use std::{
    ffi::{CStr, c_char, c_void},
    time::Instant,
};

use super::{expand_scenarios_tokens, scenarios_args, write_feature};

fn fresh_args(feature: &str) -> (tempfile::TempDir, crate::macros::scenarios::macro_args::ScenariosArgs) {
    let (temp, path) = write_feature(feature).expect("probe feature writes");
    (temp, scenarios_args(path.as_path()))
}

const RTLD_DEFAULT: *mut c_void = std::ptr::null_mut();

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type ResetFn = unsafe extern "C" fn();
type ReadFn = unsafe extern "C" fn(*mut u64, *mut u64);

fn malloc_probe_functions() -> Option<(ResetFn, ReadFn)> {
    let reset_name = CStr::from_bytes_with_nul(b"malloc_probe_reset\0").ok()?;
    let read_name = CStr::from_bytes_with_nul(b"malloc_probe_read\0").ok()?;
    // SAFETY: resolves symbols from the preloaded malloc interposer.
    let reset = unsafe { dlsym(RTLD_DEFAULT, reset_name.as_ptr().cast()) };
    // SAFETY: same lookup for the read function.
    let read = unsafe { dlsym(RTLD_DEFAULT, read_name.as_ptr().cast()) };
    if reset.is_null() || read.is_null() {
        return None;
    }
    // SAFETY: signatures match the interposer exports.
    Some(unsafe {
        (
            std::mem::transmute::<*mut c_void, ResetFn>(reset),
            std::mem::transmute::<*mut c_void, ReadFn>(read),
        )
    })
}

fn large_outline_feature(rows: usize, steps: usize) -> String {
    use std::fmt::Write as _;

    let mut text = String::from("Feature: Large outline\n");
    text.push_str("  Scenario Outline: render <plan> for <item>\n");
    for index in 0..steps {
        let _ = writeln!(text, "    Given step {index} uses <plan> and <item>");
    }
    text.push_str("    Examples:\n      | plan | item  | count |\n");
    for index in 0..rows {
        let _ = writeln!(text, "      | plan{index} | item{index} | {index} |");
    }
    text
}

#[test]
fn measure_outline_expansion() {
    let (reset, read) = malloc_probe_functions().expect("MALLOC_PROBE preload must export counters");
    for (rows, steps) in [(40usize, 6usize), (400usize, 12usize)] {
        let feature = large_outline_feature(rows, steps);
        let (warm_temp, warm_args) = fresh_args(&feature);
        let warm = expand_scenarios_tokens(warm_args).to_string();
        assert!(
            warm.contains(&format!("render plan{} for item{}", rows - 1, rows - 1)),
            "warm-up expansion should render the last row"
        );
        drop(warm_temp);
        let mut time_ns = Vec::new();
        let mut allocs = Vec::new();
        let mut bytes = Vec::new();
        for _ in 0..7 {
            let (temp, args) = fresh_args(&feature);
            // SAFETY: counter reset takes no arguments and cannot alias Rust data.
            unsafe { reset() };
            let mut calls = 0_u64;
            let mut size = 0_u64;
            let started = Instant::now();
            let tokens = expand_scenarios_tokens(args);
            let elapsed = started.elapsed();
            // SAFETY: reads the two counters into distinct local variables.
            unsafe { read(&mut calls, &mut size) };
            let rendered = tokens.to_string();
            assert!(
                rendered.contains(&format!(
                    "step 0 uses plan{} and item{}",
                    rows - 1,
                    rows - 1
                )),
                "expansion should render the last row's first step"
            );
            time_ns.push(elapsed.as_nanos());
            allocs.push(calls);
            bytes.push(size);
            drop(temp);
        }
        time_ns.sort_unstable();
        allocs.sort_unstable();
        bytes.sort_unstable();
        let mid = time_ns.len() / 2;
        eprintln!(
            concat!(
                "PERF rows={} steps={} time_ns_median={} time_ns_min={} ",
                "time_ns_max={} alloc_calls_median={} alloc_bytes_median={}",
            ),
            rows,
            steps,
            time_ns[mid],
            time_ns[0],
            time_ns[time_ns.len() - 1],
            allocs[mid],
            bytes[mid]
        );
    }
}

fn many_field_outline_feature(rows: usize, steps: usize, table_cells: usize) -> String {
    use std::fmt::Write as _;

    let mut text = String::from("Feature: Many fields\n");
    text.push_str("  Scenario Outline: many <plan> for <item>\n");
    for step_index in 0..steps {
        let _ = writeln!(text, "    Given step {step_index} uses <plan> and <item>");
        if step_index % 2 == 0 {
            let _ = writeln!(text, "      \"\"\"");
            let _ = writeln!(text, "      doc {step_index} for <count> and <item>");
            let _ = writeln!(text, "      \"\"\"");
        } else {
            for row_index in 0..2 {
                let _ = write!(text, "      |");
                for cell_index in 0..table_cells {
                    let _ = write!(
                        text,
                        " cell {step_index}.{row_index}.{cell_index} <item> |"
                    );
                }
                let _ = writeln!(text);
            }
        }
    }
    text.push_str("    Examples:\n      | plan | item  | count |\n");
    for index in 0..rows {
        let _ = writeln!(text, "      | plan{index} | item{index} | {index} |");
    }
    text
}

#[test]
fn measure_many_field_outline_expansion() {
    let (reset, read) = malloc_probe_functions().expect("MALLOC_PROBE preload must export counters");
    for (rows, steps, table_cells) in [(100usize, 20usize, 4usize), (400, 20, 4)] {
        let feature = many_field_outline_feature(rows, steps, table_cells);
        let (warm_temp, warm_args) = fresh_args(&feature);
        let warm = expand_scenarios_tokens(warm_args).to_string();
        assert!(
            warm.contains(&format!("many plan{} for item{}", rows - 1, rows - 1)),
            "warm-up expansion should render the last row"
        );
        drop(warm_temp);
        let mut time_ns = Vec::new();
        let mut allocs = Vec::new();
        let mut bytes = Vec::new();
        for _ in 0..7 {
            let (temp, args) = fresh_args(&feature);
            // SAFETY: counter reset takes no arguments and cannot alias Rust data.
            unsafe { reset() };
            let mut calls = 0_u64;
            let mut size = 0_u64;
            let started = Instant::now();
            let tokens = expand_scenarios_tokens(args);
            let elapsed = started.elapsed();
            // SAFETY: reads the two counters into distinct local variables.
            unsafe { read(&mut calls, &mut size) };
            let rendered = tokens.to_string();
            assert!(
                rendered.contains(&format!(
                    "step 0 uses plan{} and item{}",
                    rows - 1,
                    rows - 1
                )),
                "expansion should render the last row's first step"
            );
            time_ns.push(elapsed.as_nanos());
            allocs.push(calls);
            bytes.push(size);
            drop(temp);
        }
        time_ns.sort_unstable();
        allocs.sort_unstable();
        bytes.sort_unstable();
        let mid = time_ns.len() / 2;
        eprintln!(
            concat!(
                "PERF many_field rows={} steps={} table_cells={} ",
                "fields={} time_ns_median={} time_ns_min={} time_ns_max={} ",
                "alloc_calls_median={} alloc_bytes_median={}",
            ),
            rows,
            steps,
            table_cells,
            1 + steps + steps / 2 + (steps - steps / 2) * 2 * table_cells,
            time_ns[mid],
            time_ns[0],
            time_ns[time_ns.len() - 1],
            allocs[mid],
            bytes[mid]
        );
    }
}
```

## Revision note

2026-12-31: recorded the `cargo-mutants` evidence, the four survivors it
exposed, the commit that closed them, and the dispositions of the equivalent
ghost mutant and the three non-compiling `Default::default()` mutants. This was
the last item before documentation/gates and PR delivery.

2026-12-31: recorded the hosted CodeScene failure on the first pushed head, the
local refactors that clear the two critical and seven advisory findings, the
dated `@codescene` directives on the three verified loops (following the
`harness_borrow` precedent), and the restored byte-length calls that keep the
Verus proof passing.

2027-01-01: recorded the passing `make test` run on `a83670623`, the
`compile-time-validation` registration fix the first full run exposed in the
two new `scenarios!` tests, the spelling-gate repairs, and the passing
`make markdownlint` run. Documentation and full gates are complete; only push,
assessments, review, and merge remain.

2027-01-01: recorded the repairs for the first completeness and proof
assessments, the `gherkin` newline span discovery, the interleaved before/after
measurements, and the revised plan-instance decision. Remaining work: commit,
push, renew the three assessments on the new head, review, and merge.

2027-01-01: recorded the second-round repairs (CodeScene refactors, inert-slot
identity check, field-specific step diagnostics, the filtered-field property,
the corrected overflow and negative-control claims, the probe reproduction
details, and the reverted hash index after the many-field measurement).
Remaining work: run gates on this tree, commit and push, renew the three
assessments on the new head, and merge.

2027-01-01: recorded the passing gates on the second-round repair tree, the
final-tree probe measurement, and the pinned-toolchain `step_macros_compile`
run; the earlier `step_macros_compile` failure under a different rustc was two
UI snapshot diagnostic-wording differences, not a branch regression. Remaining
work: commit and push, renew the three assessments on the new head, and merge.

2027-01-01: recorded the third-round assessment follow-ups (many-field scaling
claim correction, compile-time scope statement, probe and interposer appendix,
`Cow::Borrowed` inert-slot assertion, and the
`verus/outline_substitution/main.rs` negative-control summary) and the second
focused `cargo-mutants` pass over the second-round repairs (15 mutants: 13
caught, 2 unviable, 0 missed). Remaining work: run gates on this tree, commit
and push, renew the three assessments on the new head, verify hosted CI, and
merge.

2027-01-02: recorded the rebase onto `origin/main` `c3295a4c2` (three proof
roots, `Arc<FeatureEntry>` loader, two-view `attached_attributes`), the
post-rebase `make verus` / `make verus-negative` / `make verus-trust-audit` /
bridge pytest / macros lib / check-fmt / markdownlint / Whitaker / typecheck
results, the two test-module splits Whitaker's `module_max_lines` required, and
the appendix probe's explicit-argument and `fresh_args` repair. Remaining work:
run the full `make test` and remaining `make lint` stages on the rebased tree,
force-push, renew the three assessments on the new head, verify hosted CI, and
merge.

2027-01-02: recorded the hosted CI success on `b4bbea0e2`, the local `cs delta`
exit 0, the full `make test` result on the rebased tree (4368 passed, one
`step_macros_compile` 120 m local-profile timeout under compile-queue
contention, 105 not run behind it), and the isolated re-run of that test.
Remaining: report the isolated re-run and hosted CI to the three assessments,
then readiness, formal review, and merge.

2027-01-02: recorded the staged completion of every `make test` leg on the
rebased tree: isolated `step_macros_compile` passed (6997.7 s), the remaining
437 cargo-spawning tests passed, workspace doctests passed, the no-default
remaining 1320 tests passed, the no-default `step_macros_compile` passed under
the CI `cargo test` command (4767.6 s), fixture lockfiles and pytest passed.
The full-run non-zero outcomes were only the two nextest 7200 s compile-test
timeouts under host compile-queue contention. Reporting these to the two
verification-incomplete assessments is the remaining step before readiness.

2027-01-02: recorded the second rebase onto `origin/main` `2165c66b0`, which
carried #1173, #1186, and #1185 and added the `source_admission` proof root and
the `VERUS_EXTRA_PROOF_FILES` variable, and the conflict resolutions in the
feature loader, proof wiring, and proof documentation. The outline proof
remains the fourth root; `make verus` verifies 43 + 19 + 28 + 32 across the
four roots with 16 controls, and the bridge/Makefile-contract pytest set is 70
passed. Remaining: run the full gates on this tree, force-push, renew the three
assessments, verify hosted CI, and merge.

2027-01-02: recorded the hosted CI outcome on the second rebase. The first
pushed head `807b672ce` failed `build-test (linux)` at Markdown line 1172
(MD018 on a wrapped `#1186`, already fixed by `5b4a97a02`) and failed `lint` at
Whitaker `module_max_lines` because the conflict resolution had restored main's
`parse_feature_source` beside the branch's header-reference helpers in
`parsing/feature/mod.rs` (438 lines). Repair `d4dd1a56b` moved the loader into
`parsing/feature/loader.rs` and the title/step header predicates into
`parsing/feature/header_references.rs`, leaving `mod.rs` at 267 lines. On
`d4dd1a56b`, hosted CI run `53314656380` and Proofs run `53314656392` are
green, local `make lint` and `make typecheck` exit 0, and `cs delta` exits 0.
Remaining: renew the three assessments on `d4dd1a56b`, then readiness, formal
review, and merge.
