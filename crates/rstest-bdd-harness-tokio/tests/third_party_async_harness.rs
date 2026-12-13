//! Behavioural test for a third-party harness that awaits the scenario body.
//!
//! The harness here is defined locally and is not recognized by the scenario
//! macros in any way. It builds a plain Tokio runtime and awaits
//! `ScenarioRunRequest::run_async`, which is the whole opt-in a harness with
//! an async runtime needs. The users' guide shows the same adapter; this test
//! keeps that guidance true by running a suspending step through it, and
//! shows the contrast with an adapter that starts a runtime and still calls
//! the blocking `run`. A third adapter drops the body while a step is
//! suspended, to pin what an abandoned scenario reports.

use std::{
    cell::RefCell,
    future::Future,
    io,
    panic::catch_unwind,
    pin::pin,
    task::{Context, Poll, Waker},
};

use rstest::fixture;
use rstest_bdd::{
    panic_message,
    reporting::{self, ScenarioStatus},
};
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

/// A harness that polls the scenario body once and then abandons it.
#[derive(Default)]
struct AbandoningHarness;

impl HarnessAdapter for AbandoningHarness {
    type Context = ();

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> HarnessResult<T> {
        let mut body = pin!(request.run_async(()));
        let mut task_context = Context::from_waker(Waker::noop());
        match body.as_mut().poll(&mut task_context) {
            Poll::Ready(outcome) => Ok(outcome),
            // The body is dropped at the end of this function, while its
            // first step is still suspended. `HarnessError` has no variant
            // for cancellation, so the only one it has stands in for it.
            Poll::Pending => Err(HarnessError::RuntimeBuildFailed(io::Error::other(
                "scenario abandoned",
            ))),
        }
    }
}

/// The scenario bound only for the abandonment test, used to find its records.
const ABANDONED_SCENARIO: &str = "A harness abandons a suspended scenario";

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

thread_local! {
    /// What the progress-logging step did on this thread, in order.
    ///
    /// Thread-local because libtest runs each test on its own thread, and
    /// every harness here keeps a scenario on the thread that started it.
    static PROGRESS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// Appends an entry to this thread's progress log.
fn log_progress(entry: &'static str) { PROGRESS.with_borrow_mut(|log| log.push(entry)); }

/// Removes and returns this thread's progress log.
fn take_progress() -> Vec<&'static str> { PROGRESS.with_borrow_mut(std::mem::take) }

/// Logs when the step future that owns it is dropped.
struct DropProbe;

impl Drop for DropProbe {
    fn drop(&mut self) { log_progress("dropped"); }
}

#[when("an async step logs its progress around one suspension")]
async fn an_async_step_logs_its_progress() {
    log_progress("entered");
    let _probe = DropProbe;
    tokio::task::yield_now().await;
    log_progress("resumed");
}

#[scenario(
    path = "tests/features/third_party_async_harness.feature",
    name = "A harness abandons a suspended scenario",
    harness = AwaitingHarness,
)]
#[ignore = "driven by abandoned_scenario_is_not_recorded_as_passed"]
fn awaiting_harness_completes_the_scenario() {}

#[scenario(
    path = "tests/features/third_party_async_harness.feature",
    name = "A harness abandons a suspended scenario",
    harness = AbandoningHarness,
)]
#[ignore = "driven by abandoned_scenario_is_not_recorded_as_passed"]
fn abandoning_harness_drops_the_scenario() {}

/// Counts the passes recorded for the scenario bound for the abandonment test.
///
/// Other tests in this process record their own scenarios concurrently, so
/// the records are read without draining and selected by scenario name.
fn recorded_passes() -> usize {
    reporting::snapshot()
        .iter()
        .filter(|record| {
            record.scenario_name() == ABANDONED_SCENARIO
                && matches!(record.status(), ScenarioStatus::Passed)
        })
        .count()
}

#[test]
fn abandoned_scenario_is_not_recorded_as_passed() {
    take_progress();
    let before = recorded_passes();
    awaiting_harness_completes_the_scenario();
    let after_completion = recorded_passes();
    assert_eq!(
        take_progress(),
        ["entered", "resumed", "dropped"],
        "a harness that awaits the body should resume the step before its future is dropped"
    );
    assert_eq!(
        after_completion,
        before + 1,
        concat!(
            "a scenario that runs to completion should be recorded as passed, which shows the ",
            "abandonment check below can observe a record",
        )
    );

    let outcome = catch_unwind(abandoning_harness_drops_the_scenario);
    assert!(
        outcome.is_err(),
        "a harness that abandons the scenario cannot return its value, so the test must fail"
    );
    assert_eq!(
        take_progress(),
        ["entered", "dropped"],
        concat!(
            "the step should have been suspended, not unreached, when the harness dropped the ",
            "body, and its future should have been dropped without being resumed",
        )
    );
    assert_eq!(
        recorded_passes(),
        after_completion,
        concat!(
            "a scenario dropped while a step was suspended never finished and must not be ",
            "recorded as passed",
        )
    );
}
