//! Behavioural test for a third-party harness that awaits the scenario body.
//!
//! The harness here is defined locally and is not recognized by the scenario
//! macros in any way. It builds a plain Tokio runtime and awaits
//! `ScenarioRunRequest::run_async`, which is the whole opt-in a harness with
//! an async runtime needs. The users' guide shows the same adapter; this test
//! keeps that guidance true by running a suspending step through it, and
//! shows the contrast with an adapter that starts a runtime and still calls
//! the blocking `run`.

use std::panic::catch_unwind;

use rstest::fixture;
use rstest_bdd::panic_message;
use rstest_bdd_harness::{HarnessAdapter, HarnessError, HarnessResult, ScenarioRunRequest};
use rstest_bdd_macros::{given, scenario, then, when};

/// A harness that awaits the scenario body on its own Tokio runtime.
#[derive(Default)]
struct AwaitingHarness;

impl HarnessAdapter for AwaitingHarness {
    type Context = ();

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> HarnessResult<T> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(HarnessError::RuntimeBuildFailed)?;
        Ok(runtime.block_on(request.run_async(())))
    }
}

/// A harness that starts a Tokio runtime but drives the body synchronously.
#[derive(Default)]
struct BlockingInsideRuntimeHarness;

impl HarnessAdapter for BlockingInsideRuntimeHarness {
    type Context = ();

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> HarnessResult<T> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(HarnessError::RuntimeBuildFailed)?;
        Ok(runtime.block_on(async { request.run(()) }))
    }
}

/// How many times the suspending step has been resumed.
#[derive(Default)]
struct Resumptions(u32);

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn resumptions() -> Resumptions { Resumptions::default() }

#[given("a third-party harness with its own runtime")]
fn a_third_party_harness_with_its_own_runtime() {
    // Panics if the harness did not start a Tokio runtime.
    let _handle = tokio::runtime::Handle::current();
}

#[when("an async step suspends twice under the third-party harness")]
async fn an_async_step_suspends_twice(resumptions: &mut Resumptions) {
    for _ in 0..2 {
        tokio::task::yield_now().await;
        resumptions.0 += 1;
    }
}

#[then("the third-party harness resumed the step twice")]
fn the_third_party_harness_resumed_the_step_twice(resumptions: &Resumptions) {
    assert_eq!(
        resumptions.0, 2,
        "a harness that awaits the scenario body should resume a suspended step"
    );
}

#[scenario(
    path = "tests/features/third_party_async_harness.feature",
    name = "A third-party harness awaits a suspending step",
    harness = AwaitingHarness,
)]
fn awaiting_harness_runs_a_suspending_step(resumptions: Resumptions) {
    assert_eq!(
        resumptions.0, 2,
        "the scenario body should see the step's completed work"
    );
}

#[scenario(
    path = "tests/features/third_party_async_harness.feature",
    name = "A third-party harness awaits a suspending step",
    harness = BlockingInsideRuntimeHarness,
)]
#[ignore = "driven by blocking_harness_inside_a_runtime_reports_the_remedy"]
fn blocking_harness_cannot_resume_a_suspending_step(#[from(resumptions)] _: Resumptions) {}

#[test]
fn blocking_harness_inside_a_runtime_reports_the_remedy() {
    let Err(payload) = catch_unwind(blocking_harness_cannot_resume_a_suspending_step) else {
        panic!("a step that suspends cannot complete when the harness drives the body with `run`");
    };
    let message = panic_message(payload.as_ref());
    assert!(
        message.contains("was run synchronously, so nothing can resume it"),
        "the failure should explain why the step could not be resumed, got: {message}"
    );
    assert!(
        message.contains("a harness that awaits the scenario body"),
        "the failure should name the remedy, got: {message}"
    );
}
