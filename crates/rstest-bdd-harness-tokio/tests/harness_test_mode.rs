//! Generated scenarios that must type-check and run in test mode.
//!
//! `trybuild` builds fixtures as binaries, which do not type-check a `#[test]`
//! body, so these scenarios live in an ordinary integration test. Each case
//! proves the macro's generated test body compiles and runs under a harness
//! that awaits the scenario body, including a third-party harness. A body that
//! returns early, and one that returns a `Result`, must keep working whether
//! the harness awaits the generated body or runs it without an executor.

use std::task::{Context, Poll, Waker};

use rstest_bdd_harness::{
    HarnessAdapter,
    HarnessResult,
    RunMode,
    ScenarioRunRequest,
    ScenarioRunner,
};
use rstest_bdd_macros::{given, scenario, then, when};

/// Satisfy the feature's `Given` step.
#[given("a precondition")]
fn precondition() {}

/// Satisfy the feature's `When` step.
#[when("an action occurs")]
fn action() {}

/// Satisfy the feature's `Then` step.
#[then("a result is produced")]
fn result() {}

/// Error type a fallible scenario body may return.
#[derive(Debug)]
struct ScenarioFailure;

/// Give the scenario bodies a fallible call to propagate with `?`.
fn may_fail() -> Result<(), ScenarioFailure> {
    "7".parse::<u8>().map(drop).map_err(|_| ScenarioFailure)
}

/// A body may leave through an explicit `return` under the Tokio harness.
#[scenario(
    path = "tests/fixtures_macros/basic.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness
)]
fn early_return_under_the_tokio_harness() {
    if may_fail().is_ok() {
        return;
    }
    panic!("the fallible helper always succeeds, so the body returns early");
}

/// A body may leave through an explicit `return` under the standard harness.
#[scenario(
    path = "tests/fixtures_macros/basic.feature",
    harness = rstest_bdd_harness::StdHarness
)]
fn early_return_under_the_standard_harness() {
    if may_fail().is_ok() {
        return;
    }
    panic!("the fallible helper always succeeds, so the body returns early");
}

/// A body may return a `Result` and use `?` under the Tokio harness.
#[scenario(
    path = "tests/fixtures_macros/basic.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness
)]
fn fallible_result_under_the_tokio_harness() -> Result<(), ScenarioFailure> {
    may_fail()?;
    Ok(())
}

/// A body may return a `Result` and use `?` under the standard harness.
#[scenario(
    path = "tests/fixtures_macros/basic.feature",
    harness = rstest_bdd_harness::StdHarness
)]
fn fallible_result_under_the_standard_harness() -> Result<(), ScenarioFailure> {
    may_fail()?;
    Ok(())
}

/// A third-party harness that awaits the scenario body on its own poll loop.
#[derive(Default)]
struct AwaitingHarness;

impl HarnessAdapter for AwaitingHarness {
    type Context = ();

    fn run<T>(&self, request: ScenarioRunRequest<'_, (), T>) -> HarnessResult<T> {
        let mut future = std::pin::pin!(request.run_async(()));
        let mut context = Context::from_waker(Waker::noop());
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => Ok(value),
            Poll::Pending => panic!("the generated body should not suspend here"),
        }
    }
}

/// The generated body runs to completion when a third-party harness awaits it.
#[scenario(path = "tests/fixtures_macros/basic.feature", harness = AwaitingHarness)]
fn with_a_third_party_awaiting_harness() {}

/// A third-party harness can build an asynchronous runner from public items.
#[test]
fn third_party_runner_surface_is_public() {
    let runner = ScenarioRunner::new_async(|(): (), mode: RunMode| async move { mode.is_async() });
    assert!(
        !runner.run(()),
        "a runner driven without an executor should report the blocking mode"
    );
}
