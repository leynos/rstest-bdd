# Stage `try_scenario` like `generate_scenario_test` (issue 762)

This ExecPlan is a living document. Keep `Progress`, `Surprises & discoveries`,
`Decision log`, and `Outcomes & retrospective` current as work proceeds.

Status: IN PROGRESS

Branch:
`issue-762-rstest-bdd-macros-stage-try-scenario-like-generate-scenario-test-instead-of-one-nine-concern-function`

Issue: <https://github.com/leynos/rstest-bdd/issues/762>

## Purpose / big picture

`#[scenario]` expansion in
`crates/rstest-bdd-macros/src/macros/scenario/mod.rs` historically carried
selector parsing, feature loading, placeholder validation, compile-time step
validation, fixture extraction, adapter resolution, `ScenarioConfig`
construction, code generation, and tracking-item emission in one function. The
sibling `scenarios!` path already stages the same work through named functions
such as `generate_scenario_test` in
`crates/rstest-bdd-macros/src/macros/scenarios/test_generation/mod.rs`.

After this change a maintainer can read one named stage per concern, and
`try_scenario` reads as an ordered orchestration. Generated tokens, every
diagnostic message, and every span stay byte-for-byte identical; the trybuild
`scenario_*.stderr` snapshots are the evidence.

## Constraints

- Keep the `scenario()` entry point and the `try_scenario` signature unchanged.
- Keep the final `quote! { #tracking #generated }` assembly unchanged.
- Preserve `ScenarioConfig`, `generate_scenario_code`, and
  `feature_tracking_item` signatures.
- Do not reword or respan any diagnostic, including
  `scenario_result_requires_unit.stderr`, `scenario_missing_step.stderr`,
  `scenario_tags_no_match.stderr`, and `scenario_unrelatable_path.stderr`.
- Keep `scenario/mod.rs` and the new module below the 400-line cap in
  `scripts/check_rs_file_lengths.py` without allowlisting.
- Stage functions speak `proc_macro2` token streams so unit tests can exercise
  success and failure paths outside an active macro expansion; conversion to
  `proc_macro::TokenStream` happens once at the `try_scenario` boundary.

## Plan of work

1. Create `scenario/expansion.rs` with a `ScenarioExpansion` data holder
   populated by direct assignment (modelled on `ScenarioTestContext`), and
   declare it from `scenario/mod.rs`.
2. Move the nine concerns into named stage functions: return-kind/runtime,
   feature and selection, validation and outline expansion, fixture extraction
   and the fallibility guard, adapter diagnostics, config assembly plus
   codegen, and tracking-item emission.
3. Turn `try_scenario` into an orchestrator and verify behaviour with the
   trybuild suite. Add stage-level unit tests for selection, validation, and
   the fallibility guard, each with success and failure cases.

## Progress

- [x] Branch renamed, pushed, and tracking `origin/`.
- [x] Lody session renamed and linked from issue 762.
- [x] Task 1: module scaffold and `ScenarioExpansion` data holder.
- [x] Task 2: stage functions with preserved diagnostics.
- [x] Task 3: thin orchestrator and stage unit tests written.
- [x] Library compile check (default features) passed on the working tree above
  `d170154d`.
- [x] `cargo test -p rstest-bdd-macros --lib --all-features`: 631 passed, 0
  failed.
- [x] `cargo +nightly-2026-08-07 fmt --all -- --check` passed; `mdtablefix`
  and `markdownlint` passed for the changed docs.
- [x] Targeted Clippy
      (`cargo clippy -p rstest-bdd-macros --all-targets --all-features -- -D warnings`)
      passed after replacing five redundant
      `map_err` closures with `syn::Error::into_compile_error`.
- [x] Committed as `e100dc81` and published as draft PR #1044.
- [x] Rebased onto `664bd861` (main); adopted #763's two-phase fixture API by
  calling `bind_wildcard_fixtures` before `extract_function_fixtures` in the
  fixture stage. Rebased commit: `546c489b`.
- [ ] Trybuild snapshots: the trybuild family was prepared and stamped, but
  the UI-lints family exceeded its fixed 1500 s preparation bound under the
  shared package-cache contention, and the timed run exhausted its 120-minute
  local profile. This is an environment bound, not a code failure. The worktree
  `target/` was then reclaimed during a session restart, so the warm trees are
  gone; hosted CI is the authoritative run for this gate.
- [ ] Full `make lint` and `make test` (hosted CI).

## Surprises & discoveries

- At this revision `try_scenario` is smaller than the issue's line reference
  because `resolve_scenario`, `validate_scenario_steps`, and
  `resolve_fixture_setup` already exist, but the concerns are still split across
  `mod.rs` and two helper modules rather than staged in one place.
- The selection and outline helpers return `proc_macro::TokenStream` errors,
  which cannot be constructed in proc-macro crate unit tests. They are being
  narrowed to `syn::Error`/`proc_macro2::TokenStream` with identical rendered
  tokens.
- `process_scenario_outline_examples` only annotates parameters that already
  exist; it does not add them. The validation-stage success test therefore
  declares the Examples column parameter and asserts the `#[case]` attribute
  was added.
- The shared build admission pool is saturated by many agents. Nested-fixture
  preparation is bounded by `PREPARATION_COMMAND_TIMEOUT` (1500 s) and can
  spend that whole budget waiting on the package-cache lock. Retrying resumes
  the nested tree; the bound must not be raised to mask this.
- This worktree's rust-analyzer LSP repeatedly ran workspace checks that held
  the build-directory lock for an hour at a time. It was paused for the gate
  runs and is resumed afterwards; no other agent's processes were touched.
- The first PR was `dirty` against an advanced main, and GitHub created no
  `pull_request` workflow run while the merge ref was unbuildable. Rebasing onto
  `664bd861` resolved the conflicts and restored CI eligibility.
- Main now offers `make prepare-nested-fixtures DEEP_QUEUE_PREPARE=1`, which
  selects the `local-deep-queue` nextest profile with a 480-minute preparation
  period. It does not raise the inner 1500 s per-command bound.

## Decision log

- Follow the real `generate_scenario_test` idiom: free functions plus a plain
  data holder, not a fluent builder.
- Keep `diagnostics.rs` as the owner of the adapter-policy rules; the new
  stage wraps its call so `try_scenario` reads as stages.
- Put stage unit tests in `scenario/expansion/tests.rs` so both the module and
  its tests stay below 400 lines.

## Verification plan

- `cargo test -p rstest-bdd-macros` (stage unit tests).
- `make check-fmt`, `make lint`, `make test` for the workspace gates.
- `cargo test -p rstest-bdd --test trybuild_macros` with zero snapshot diff.
- `make markdownlint`.
