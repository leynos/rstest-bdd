//! Compile-pass fixture: a third-party adapter can opt in through the public
//! `RunMode` and `ScenarioRunner::new_async` surface without naming a
//! first-party harness type.

use std::task::{Context, Poll, Waker};

use rstest_bdd_harness::{
    HarnessAdapter,
    HarnessResult,
    RunMode,
    ScenarioRunRequest,
    ScenarioRunner,
};
use rstest_bdd_macros::{given, scenario, then, when};

/// A harness that awaits the generated body on its own executor.
#[derive(Default)]
struct AwaitingHarness;

impl HarnessAdapter for AwaitingHarness {
    type Context = ();

    fn run<T>(&self, request: ScenarioRunRequest<'_, (), T>) -> HarnessResult<T> {
        // The generated body is ready on its first poll because this fixture's
        // steps are synchronous; a real adapter awaits the future.
        let mut future = std::pin::pin!(request.run_async(()));
        let mut context = Context::from_waker(Waker::noop());
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => Ok(value),
            Poll::Pending => panic!("the generated body should not suspend here"),
        }
    }
}

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(path = "basic.feature", harness = AwaitingHarness)]
fn with_a_third_party_awaiting_harness() {}

const _: &str = include_str!("basic.feature");

fn main() {
    // Keep the run-mode and runner surface compile-checked even though the
    // scenario above reaches it through the generated body.
    let _runner = ScenarioRunner::new_async(|(): (), mode: RunMode| async move { mode.is_async() });
}