# Known issues

## Result-containing wrapper returns remain payloads

- **Status:** Open by design; tracked by ADR-0019.
- **Affected usage:** Steps returning `Box<Result<..>>`, `Option<Result<..>>`,
  `&Result<..>`, or a type with `Deref<Target = Result<..>>`.
- **Symptom:** The outer type is treated as a value. An `Err` inside it is not
  propagated as a scenario failure and can be stored as a payload.
- **Reproduction:** See the `boxed_result`, `optional_result`,
  `reference_result`, and `deref_result` cases in
  `crates/rstest-bdd/tests/step_return_dispatch.rs` and the behavioural
  `step_return_boxed_result.feature` regression.
- **Workaround:** Return `Result<T, E>` directly, or use `#[when(result)]`
  when the return is itself result-like and the explicit interpretation is
  intentional.
- **Next steps:** Keep the structural regressions. Do not add dereferencing or
  unwrapping to the classifier without a new ADR: those changes redefine which
  user values are payloads.

## rustc internal compiler error (ICE) with mutable world macro

- **Status:** Open; gated by the `mutable_world_macro` Cargo feature.
- **Affected toolchains:** Rust toolchains that still trigger the ICE. This
  repository pins a toolchain in `rust-toolchain.toml` to keep contributor
  behaviour consistent.
- **Symptom:** Enabling `--features mutable_world_macro` and compiling the
  macro-driven test `tests/mutable_world_macro.rs` triggers a rustc internal
  compiler error (ICE) during macro expansion.
- **Reproduction:**

  ```bash
  cargo test -p rstest-bdd --features mutable_world_macro \
    -- tests::macro_world::mutable_world
  ```

- **Workaround:** The scenario is mirrored by the context-level regression
  test in `crates/rstest-bdd/tests/mutable_fixture.rs`, which avoids the macro
  path that currently triggers the compiler bug. The macro-driven test is
  guarded behind the feature flag until the upstream issue is resolved.
- **Next steps:** Once an upstream rustc issue is filed, update this section
  with the issue number and remove the feature gate when the fix ships.

## Async step functions in async scenarios

- **Status:** Resolved (2026-01-30); async step bodies run natively under async
  scenario runtimes.
- **Affected usage:** `scenarios!` with `runtime = "tokio-current-thread"` and
  `#[scenario]` combined with `#[tokio::test(flavor = "current_thread")]`.
- **Behaviour:** Step functions may now be `async fn`. Async scenarios execute
  each step by awaiting the registered async handler, keeping fixture borrows
  valid across `.await` points.
- **Notes:** Async step functions remain Tokio current-thread only. When an
  async-only step runs under a synchronous scenario, `rstest-bdd` falls back to
  a per-step Tokio runtime and will refuse to do so if a Tokio runtime is
  already running on the current thread.

## Missing-harness diagnostics still name the reserved fixture key

- **Status:** Open; tracked by roadmap 12.2.8.
- **Affected usage:** A step that requests the harness context through
  `Harness<T>`/`HarnessMut<T>` when its scenario did not run through a
  context-providing harness.
- **Symptom:** The run-time error still names `rstest_bdd_harness_context`,
  even though the step asked through an extractor, and it reads as a generic
  missing-fixture failure rather than a harness-specific diagnostic. The
  wrapper reports
  `Missing fixture 'rstest_bdd_harness_context' of type
  'Harness < '_ , CountingContext >' for step function '…'`.
  Pre-validation reports the same key in its missing list and suggests
  `Select a harness-backed scenario so rstest_bdd_harness_context is inserted`.
  Both messages name the extractor type recorded for the parameter, so the
  failure still points back to the step's own signature.
- **Workaround:** Bind the scenario to a harness whose
  `HarnessAdapter::Context` matches the type the step requests, and whose `run`
  calls `request.run(context)`. A non-unit context is not enough on its own:
  `TokioHarness` supplies `TokioTestContext`, which does not satisfy a step
  requesting `Harness<'_, gpui::TestAppContext>`. The reserved key is an
  implementation detail of that injection, not a fixture a suite should add
  itself.
- **Next steps:** Roadmap 12.2.8 replaces the wording with a harness-aware
  diagnostic that names the extractor request and the scenario's missing
  harness, without requiring every locale to keep the reserved key. The
  `StepError` enum and the `.ftl` catalogues change together, so the work is
  scheduled separately from the typed extractor delivery.
