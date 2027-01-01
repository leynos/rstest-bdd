//! Cancelling an awaited scenario must not publish an incomplete run.
//!
//! A scenario declared without a harness on an `async fn` is driven by the
//! executor attribute on its generated test, which may drop the future at any
//! `.await` when the test is cancelled. These tests poll the generated
//! scenario once and cancel it at a suspension point in a step and in the
//! user body, checking that nothing is recorded. An uncancelled run of the
//! same steps records exactly one pass, showing the record sink was observed.

use std::cell::RefCell;

use rstest_bdd::reporting::{self, ScenarioRecord, ScenarioStatus};
use rstest_bdd_macros::{given, scenario, then, when};

/// Scenario name for the cancellation during a step.
const CANCELS_IN_STEP: &str = "Cancellation during a suspending step records nothing";
/// Scenario name for the cancellation in the user body.
const CANCELS_IN_BODY: &str = "Cancellation in the user body records nothing";
/// Scenario name for the run that completes and records a pass.
const COMPLETES: &str = "An uncancelled awaited scenario records its pass";

thread_local! {
    /// Steps this thread reached, in order, for the cancellation tests.
    static REACHED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// Appends a step entry to this thread's progress log.
fn note(entry: &'static str) { REACHED.with_borrow_mut(|entries| entries.push(entry)); }

/// Removes and returns this thread's progress log.
fn take_reached() -> Vec<&'static str> { REACHED.with_borrow_mut(std::mem::take) }

#[given("an awaited scenario cancellation probe is armed")]
fn probe_is_armed() { note("armed"); }

#[when("an async step suspends forever")]
async fn suspends_forever() {
    note("suspended");
    std::future::pending::<()>().await;
}

#[then("the cancellation probe reports it was reached")]
fn probe_reached() { note("reached"); }

#[scenario(
    path = "tests/features/async_scenario_cancellation.feature",
    name = "Cancellation during a suspending step records nothing",
    attributes = rstest_bdd_harness::DefaultAttributePolicy,
)]
#[test_attr(rstest_bdd_test_macros::cancel_after_first_poll)]
async fn cancels_during_step() {}

#[scenario(
    path = "tests/features/async_scenario_cancellation.feature",
    name = "Cancellation in the user body records nothing",
    attributes = rstest_bdd_harness::DefaultAttributePolicy,
)]
#[test_attr(rstest_bdd_test_macros::cancel_after_first_poll)]
async fn cancels_in_body() { std::future::pending::<()>().await; }

#[scenario(
    path = "tests/features/async_scenario_cancellation.feature",
    name = "An uncancelled awaited scenario records its pass"
)]
#[tokio::test(flavor = "current_thread")]
#[ignore = "driven by an_uncancelled_awaited_scenario_records_one_pass"]
async fn completes_normally() {}

/// Returns the records this binary published for the named scenario.
fn records_named(name: &str) -> Vec<ScenarioRecord> {
    reporting::snapshot()
        .into_iter()
        .filter(|record| record.scenario_name() == name)
        .collect()
}

#[test]
fn cancelling_a_suspending_step_records_nothing() {
    take_reached();
    cancels_during_step();
    assert_eq!(
        take_reached(),
        ["armed", "suspended"],
        "the scenario should suspend during its async step before cancellation drops it"
    );
    assert!(
        records_named(CANCELS_IN_STEP).is_empty(),
        "cancelling during a step must not publish a partial or failed record"
    );
}

#[test]
fn cancelling_the_user_body_records_nothing() {
    take_reached();
    cancels_in_body();
    assert_eq!(
        take_reached(),
        ["armed", "reached"],
        "every step should finish before the user body suspends"
    );
    assert!(
        records_named(CANCELS_IN_BODY).is_empty(),
        "cancelling in the user body after the steps passed must not publish a pass"
    );
}

#[test]
fn an_uncancelled_awaited_scenario_records_one_pass() {
    take_reached();
    completes_normally();
    assert_eq!(
        take_reached(),
        ["armed", "reached"],
        "the uncancelled control should run every step"
    );
    let records = records_named(COMPLETES);
    assert_eq!(
        records.len(),
        1,
        "the uncancelled control should publish exactly one record"
    );
    let Some(record) = records.first() else {
        panic!("the uncancelled control should publish one record");
    };
    assert!(
        matches!(record.status(), ScenarioStatus::Passed),
        "the uncancelled control should publish a pass, got {:?}",
        record.status()
    );
}
