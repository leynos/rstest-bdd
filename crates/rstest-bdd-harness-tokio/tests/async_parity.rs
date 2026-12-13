//! Parity between harness-driven and native async step execution.
//!
//! `TokioHarness` awaits the same native async step path that an `async fn`
//! scenario uses, so the two must agree on what a scenario does when a step
//! skips, panics, or returns an error after it has suspended, and on how
//! fixtures are shared between steps. Each scenario here is therefore bound
//! twice — once through the harness and once as a native async test — and the
//! two bindings are compared rather than asserted separately: a difference in
//! the steps that ran, or in the failure a caller sees, fails the comparison
//! whichever side changed.

use std::{cell::RefCell, panic::catch_unwind};

use rstest::{fixture, rstest};
use rstest_bdd::{assert_scenario_skipped, panic_message, reporting};
use rstest_bdd_macros::{given, scenario, then, when};

/// The feature every scenario in this suite is bound from.
const FEATURE: &str = "tests/features/async_parity.feature";
/// The scenario bound only for the reporting test, used to find its records.
const REPORTED_SKIP_SCENARIO: &str = "A skip after suspending is reported";
/// The message the skipping step supplies.
const SKIP_MESSAGE: &str = "parity skip";

thread_local! {
    /// The steps and scenario bodies that ran on this thread, in order.
    ///
    /// Thread-local because libtest runs each test on its own thread, and
    /// both the harness and a current-thread Tokio test keep a scenario on
    /// the thread that started it.
    static EVENTS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// Appends an event to this thread's log.
fn record(event: &'static str) { EVENTS.with_borrow_mut(|events| events.push(event)); }

/// Removes and returns this thread's log.
fn take_events() -> Vec<&'static str> { EVENTS.with_borrow_mut(std::mem::take) }

/// A counter fixture mutated by steps on either side of a suspension.
#[derive(Debug, Default)]
struct Counter(u32);

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn counter() -> Counter { Counter::default() }

#[given("the parity log is empty")]
fn the_parity_log_is_empty() { record("given"); }

#[when("an async step skips after suspending")]
async fn an_async_step_skips_after_suspending() {
    record("when:before");
    tokio::task::yield_now().await;
    record("when:after");
    rstest_bdd::skip!("parity skip");
}

#[when("an async step panics after suspending")]
async fn an_async_step_panics_after_suspending() {
    record("when:before");
    tokio::task::yield_now().await;
    record("when:after");
    panic!("parity panic");
}

#[when("an async step fails after suspending")]
async fn an_async_step_fails_after_suspending() -> Result<(), &'static str> {
    record("when:before");
    tokio::task::yield_now().await;
    record("when:after");
    Err("parity failure")
}

#[then("a later step records that it ran")]
fn a_later_step_records_that_it_ran() { record("then"); }

#[given(expr = "a parity counter at {start}")]
fn a_parity_counter_at(counter: &mut Counter, start: u32) { counter.0 = start; }

#[when("an async step doubles the counter after suspending")]
async fn an_async_step_doubles_the_counter(counter: &mut Counter) {
    let before = counter.0;
    tokio::task::yield_now().await;
    counter.0 = before * 2;
}

#[then(expr = "the parity counter is {expected}")]
fn the_parity_counter_is(counter: &Counter, expected: u32) {
    assert_eq!(
        counter.0, expected,
        "each step should see the value the previous step left behind"
    );
}

// Each of the three scenarios below is bound twice: through the harness, and
// as a native async test. The bindings are ignored as tests in their own
// right, because the comparison tests drive them and need each outcome as a
// value.

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "An async step skips after suspending",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
#[ignore = "driven by the parity comparison tests"]
fn harness_skip() { record("body"); }

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "An async step skips after suspending"
)]
#[ignore = "driven by the parity comparison tests"]
#[tokio::test(flavor = "current_thread")]
async fn native_skip() { record("body"); }

// Bound separately from the skip scenario above so that only the reporting
// test produces records under this scenario's name.
#[scenario(
    path = "tests/features/async_parity.feature",
    name = "A skip after suspending is reported",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
#[ignore = "driven by skip_is_reported_the_same_way_on_both_paths"]
fn harness_reported_skip() { record("body"); }

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "A skip after suspending is reported"
)]
#[ignore = "driven by skip_is_reported_the_same_way_on_both_paths"]
#[tokio::test(flavor = "current_thread")]
async fn native_reported_skip() { record("body"); }

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "An async step panics after suspending",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
#[ignore = "driven by the parity comparison tests"]
fn harness_panic() { record("body"); }

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "An async step panics after suspending"
)]
#[ignore = "driven by the parity comparison tests"]
#[tokio::test(flavor = "current_thread")]
async fn native_panic() { record("body"); }

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "An async step fails after suspending",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
#[ignore = "driven by the parity comparison tests"]
fn harness_error() { record("body"); }

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "An async step fails after suspending"
)]
#[ignore = "driven by the parity comparison tests"]
#[tokio::test(flavor = "current_thread")]
async fn native_error() { record("body"); }

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "A mutable fixture is shared across suspended steps",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn harness_shares_a_mutable_fixture(counter: Counter) {
    assert_eq!(
        counter.0, 4,
        "the scenario body should see the fixture the steps mutated under the harness"
    );
}

#[scenario(
    path = "tests/features/async_parity.feature",
    name = "A mutable fixture is shared across suspended steps"
)]
#[tokio::test(flavor = "current_thread")]
async fn native_shares_a_mutable_fixture(counter: Counter) {
    assert_eq!(
        counter.0, 4,
        "the scenario body should see the fixture the steps mutated on the native path"
    );
}

/// What a caller can observe from running one scenario binding.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The steps and scenario body that ran, in order.
    events: Vec<&'static str>,
    /// The panic message, when the scenario failed.
    failure: Option<String>,
}

/// Runs one scenario binding and captures what it did.
fn observe(scenario: fn()) -> Outcome {
    take_events();
    let failure = catch_unwind(scenario)
        .err()
        .map(|payload| panic_message(payload.as_ref()));
    Outcome {
        events: take_events(),
        failure,
    }
}

#[rstest]
#[case::skip(harness_skip, native_skip, None)]
#[case::panic(harness_panic, native_panic, Some("parity panic"))]
#[case::step_error(harness_error, native_error, Some("parity failure"))]
fn outcome_matches_the_native_async_path(
    #[case] harness: fn(),
    #[case] native: fn(),
    #[case] expected_failure: Option<&str>,
) {
    let harness_outcome = observe(harness);
    let native_outcome = observe(native);

    assert_eq!(
        harness_outcome, native_outcome,
        concat!(
            "the harness-driven scenario should run the same steps and fail the same way as ",
            "the native async scenario",
        )
    );
    assert_eq!(
        harness_outcome.events,
        ["given", "when:before", "when:after"],
        "the step should be resumed after it suspends, and nothing after it should run"
    );
    match (harness_outcome.failure.as_deref(), expected_failure) {
        (None, None) => {}
        (Some(message), Some(fragment)) => assert!(
            message.contains(fragment),
            "the failure should carry the step's own message `{fragment}`, got: {message}"
        ),
        (actual, expected) => {
            panic!("expected failure {expected:?}, but the scenario reported {actual:?}")
        }
    }
}

/// Returns the reporting records for the scenario bound for the reporting test.
///
/// Other tests in this process record their own scenarios concurrently, so
/// the records are read without draining and selected by scenario name.
fn reported_skip_records() -> Vec<reporting::ScenarioRecord> {
    reporting::snapshot()
        .into_iter()
        .filter(|record| {
            record.feature_path().ends_with(FEATURE)
                && record.scenario_name() == REPORTED_SKIP_SCENARIO
        })
        .collect()
}

/// Runs one binding and returns the records it added.
///
/// # Panics
///
/// Panics when the binding adds no record of its own.
fn records_added_by(binding: fn(), path: &str) -> Vec<reporting::ScenarioRecord> {
    let before = reported_skip_records().len();
    binding();
    let added: Vec<_> = reported_skip_records().into_iter().skip(before).collect();
    assert!(
        !added.is_empty(),
        "the {path} binding should record the skipped scenario itself"
    );
    added
}

#[test]
fn skip_is_reported_the_same_way_on_both_paths() {
    let harness_records = records_added_by(harness_reported_skip, "harness");
    let native_records = records_added_by(native_reported_skip, "native");

    for record in harness_records.iter().chain(&native_records) {
        let details = assert_scenario_skipped!(
            record.status(),
            message = SKIP_MESSAGE,
            allow_skipped = true,
            forced_failure = false,
        );
        assert_eq!(
            details.message(),
            Some(SKIP_MESSAGE),
            "each path should report the message the step supplied"
        );
    }
}
