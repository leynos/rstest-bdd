//! Integration tests verifying that `#[scenario]` works with this crate's
//! Tokio harness adapter and attribute policy.
//!
//! These tests prove end-to-end that:
//! - `TokioHarness` provides an active Tokio current-thread runtime during step execution.
//! - `TokioAttributePolicy` can be combined with `TokioHarness`.
//! - `spawn_local` succeeds in step functions, confirming the `LocalSet` + `current_thread` wiring.

use rstest_bdd::Harness;
use rstest_bdd_harness_tokio::TokioTestContext;
use rstest_bdd_macros::{given, scenario, scenarios, then, when};

#[given("the Tokio runtime is active")]
fn tokio_runtime_is_active() {
    // Panics if no Tokio runtime is active on the current thread.
    let _handle = tokio::runtime::Handle::current();
}

#[when("a Tokio handle is obtained")]
fn tokio_handle_is_obtained() { let _handle = tokio::runtime::Handle::current(); }

#[then("the handle confirms current-thread execution")]
fn handle_confirms_current_thread() {
    // `spawn_local` panics if no `LocalSet` context is active. Successfully
    // calling it proves the current-thread + LocalSet wiring provided by
    // TokioHarness. On a multi-threaded runtime without a `LocalSet`, this
    // would panic.
    tokio::task::spawn_local(async {});
}

#[given("a Tokio harness context is injected")]
fn tokio_harness_context_is_injected(
    #[from(rstest_bdd_harness_context)] context: &TokioTestContext,
) {
    let _handle = context.handle();
}

#[when("the Tokio harness context handle is accessed")]
fn tokio_harness_context_handle_is_accessed(
    #[from(rstest_bdd_harness_context)] context: &TokioTestContext,
) {
    assert_eq!(
        context.handle().runtime_flavor(),
        tokio::runtime::RuntimeFlavor::CurrentThread
    );
}

/// Asserts that `TokioHarness`, not a test attribute, provides the runtime.
///
/// `#[tokio::test]` can provide a runtime, but it cannot inject the reserved
/// `rstest_bdd_harness_context` fixture. Requiring `TokioTestContext` makes the
/// override scenario fail if execution is attribute-only.
#[then("the injected Tokio context proves harness ownership")]
fn injected_tokio_context_proves_harness_ownership(
    #[from(rstest_bdd_harness_context)] context: &TokioTestContext,
) {
    assert_eq!(
        tokio::runtime::Handle::current().runtime_flavor(),
        context.handle().runtime_flavor()
    );
}

#[then("the Tokio runtime remains available")]
fn tokio_runtime_remains_available() { let _handle = tokio::runtime::Handle::current(); }

/// Tests `#[scenario]` with `harness = TokioHarness` only.
///
/// This is one of the runtime integration coverage points for the
/// harness-led-default attribute-policy inference defined in ADR-0008: the
/// macro is called with `harness = TokioHarness` and no `attributes = ...`,
/// so the macro infers `TokioAttributePolicy` and emits the Tokio test
/// attributes (with `#[tokio::test]` filtered for sync signatures). The
/// scenario steps reach into `tokio::runtime::Handle::current()` and
/// `spawn_local`, which would panic if the harness had not stood up a
/// current-thread Tokio runtime + `LocalSet`. See
/// `tests/macro_compile.rs::tokio_snapshots_encode_attribute_boundaries`
/// for the corresponding macro-output snapshot coverage.
#[scenario(
    path = "tests/features/tokio_harness.feature",
    name = "Tokio runtime is active during step execution",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn scenario_runs_inside_tokio_runtime() {}

/// Tests `#[scenario]` with both `TokioHarness` and `TokioAttributePolicy`.
#[scenario(
    path = "tests/features/tokio_harness.feature",
    name = "Tokio harness with attribute policy",
    harness = rstest_bdd_harness_tokio::TokioHarness,
    attributes = rstest_bdd_harness_tokio::TokioAttributePolicy,
)]
fn scenario_runs_with_harness_and_policy() {}

/// Tests that an explicit default attribute policy can override harness-led
/// Tokio test attributes while the selected harness still provides a runtime.
#[scenario(
    path = "tests/features/tokio_harness.feature",
    name = "Tokio harness with default attribute override",
    harness = rstest_bdd_harness_tokio::TokioHarness,
    attributes = rstest_bdd_harness::DefaultAttributePolicy,
)]
fn scenario_runs_with_harness_and_default_policy_override() {}

/// Tests `#[scenario]` with `TokioAttributePolicy` and no harness.
#[scenario(
    path = "tests/features/tokio_harness.feature",
    name = "Tokio attribute policy without harness",
    attributes = rstest_bdd_harness_tokio::TokioAttributePolicy,
)]
async fn scenario_runs_with_attribute_policy_only() {}

// --- Async step definitions for TokioHarness ---

#[given("an async extractor step reads the Tokio context")]
async fn async_extractor_step_reads_the_tokio_context(cx: Harness<'_, TokioTestContext>) {
    // The context's handle proves a real Tokio runtime supplied it, and
    // `try_current` proves the async body is polled inside that runtime.
    assert_eq!(
        cx.handle().runtime_flavor(),
        tokio::runtime::RuntimeFlavor::CurrentThread,
        "the extractor should reach the harness's current-thread runtime"
    );
    assert!(
        tokio::runtime::Handle::try_current().is_ok(),
        "the async step body should be polled inside a Tokio runtime"
    );
    // Await only an immediately-ready future so the scenario does not depend
    // on timer or scheduler behaviour (R8).
    std::future::ready(()).await;
}

#[given("an async given step runs")]
async fn async_given_step(#[from(rstest_bdd_harness_context)] ctx: &TokioTestContext) {
    // Obtaining the handle proves the step is executing inside the harness runtime.
    let _handle = ctx.handle();
}

#[when("an async when step runs")]
async fn async_when_step(#[from(rstest_bdd_harness_context)] ctx: &TokioTestContext) {
    let _handle = ctx.handle();
}

#[then("the async steps completed")]
async fn async_steps_completed(#[from(rstest_bdd_harness_context)] ctx: &TokioTestContext) {
    // Spawning a local task confirms the LocalSet is active, not just the handle.
    tokio::task::spawn_local(async {});
    let _handle = ctx.handle();
}

/// Tests that `async fn` step definitions work with `TokioHarness`.
///
/// Pairs with [`scenario_runs_inside_tokio_runtime`] as runtime integration
/// coverage for the harness-led-default policy: the macro is invoked with
/// `harness = TokioHarness` and no `attributes = ...`, async step bodies
/// reach for `Handle::current()` and `spawn_local`, and the steps run only
/// because `TokioHarness` supplied the inferred runtime contract.
#[scenario(
    path = "tests/features/tokio_harness.feature",
    name = "Async step definitions execute under TokioHarness",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn scenario_async_steps_under_tokio_harness() {}

/// Proves an asynchronous step can take the harness context through the typed
/// extractor rather than the legacy attribute, and still runs under
/// `TokioHarness`'s current-thread runtime and `LocalSet`.
#[scenario(
    path = "tests/features/tokio_harness.feature",
    name = "Async extractor steps borrow the Tokio context",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn scenario_async_extractor_under_tokio_harness() {}

// Runtime integration coverage for the `scenarios!` form of the
// harness-led-default policy: no `attributes = ...` is supplied, so the macro
// infers `TokioAttributePolicy` from the first-party `TokioHarness` path. The
// generated tests run only when `TokioHarness` makes a current-thread runtime
// available to each step body.
scenarios!(
    "tests/features/tokio_harness_scenarios",
    harness = rstest_bdd_harness_tokio::TokioHarness,
);
