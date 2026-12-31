//! The step vocabulary and the action log the macro differential fixtures share.
//!
//! Every scenario in the differential feature files names one of these steps.
//! The log is a thread-local vector, so a scenario that runs on the test
//! thread — whether directly, under a custom harness that runs the body on the
//! same thread, or as a `scenarios!`-generated rstest case — records the exact
//! order its handlers ran in. A scenario that continues past its terminal
//! event would either log an unregistered text or overrun the predicted list,
//! and the differential comparisons catch that disagreement.

use std::cell::RefCell;

use rstest_bdd::{StepResult, skipped};
use rstest_bdd_macros::{given, then, when};

/// The feature every differential scenario comes from.
pub(crate) const FEATURE_PATH: &str = "tests/features/macro_differential/vocabulary.feature";

/// The feature the policy-dependent scenarios come from.
pub(crate) const POLICY_FEATURE_PATH: &str =
    "tests/features/macro_differential_policy/policy.feature";

/// The reason the `@allow_skipped` scenario's skip step supplies.
pub(crate) const ALLOWED_SKIP_MESSAGE: &str = "the differential skip";

/// The reason the unattributed skip step supplies.
pub(crate) const UNATTRIBUTED_SKIP_MESSAGE: &str = "the differential plain skip";

/// The message the failing step wraps its error in.
pub(crate) const FAILURE_MESSAGE: &str = "the differential step failed";

thread_local! {
    /// What the differential handlers recorded on this test thread, in order.
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };

    /// The value the scenario's value fixture starts with.
    static VALUE: RefCell<usize> = const { RefCell::new(0) };
}

/// Replace the value the fixture starts with.
pub(crate) fn set_value(value: usize) { VALUE.with(|slot| *slot.borrow_mut() = value); }

/// Reset the value the fixture starts with.
pub(crate) fn clear_value() { VALUE.with(|slot| *slot.borrow_mut() = 0); }

/// The value the fixture starts with.
pub(crate) fn initial_value() -> usize { VALUE.with(|slot| *slot.borrow()) }

/// Replace the per-thread log with exactly `entries`.
pub(crate) fn replace_log(entries: &[String]) {
    LOG.with(|log| *log.borrow_mut() = entries.to_vec());
}

/// Append an event to the per-thread log.
pub(crate) fn push_log(entry: impl Into<String>) {
    LOG.with(|log| log.borrow_mut().push(entry.into()));
}

/// The per-thread log, cloned.
pub(crate) fn snapshot_log() -> Vec<String> { LOG.with(|log| log.borrow().clone()) }

/// The value fixture's type, distinct from every other type in the binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DifferentialValue(pub(crate) usize);

/// Clear the log.
#[given("the differential log is empty")]
fn the_differential_log_is_empty() { LOG.with(|log| log.borrow_mut().clear()); }

/// Record a literal entry in the log.
#[given(expr = "the differential log records {entry}")]
fn the_differential_log_records(entry: String) { push_log(entry); }

/// Record a row entry for an outline.
#[when(expr = "the differential row {row} is recorded")]
fn the_differential_row_is_recorded(row: String) { push_log(format!("row:{row}")); }

/// Return a value the previous step's fixture receives.
#[when(expr = "the differential value {value:usize} is returned")]
fn the_differential_value_is_returned(value: usize) -> DifferentialValue {
    push_log(format!("returned:{value}"));
    DifferentialValue(value)
}

/// The fixture declaration; the context supplies the cell.
#[rstest::fixture]
pub(crate) fn differential_value_fixture() -> DifferentialValue {
    DifferentialValue(initial_value())
}

/// Assert the whole log equals the rendered list.
#[then(expr = "the differential log is [{expected}]")]
fn the_differential_log_is(expected: String) {
    let actual = snapshot_log();
    let expected: Vec<String> = expected.split(", ").map(str::to_owned).collect();
    assert_eq!(
        actual, expected,
        "the differential log must match the steps that ran"
    );
}

/// Ask for a skip with a reason, as a returned value.
#[given("the differential skip step")]
fn the_differential_skip_step() -> StepResult<()> {
    push_log("skip");
    skipped(UNATTRIBUTED_SKIP_MESSAGE)
}

/// Ask for a skip whose reason names the allowed scenario.
#[given("the differential allowed skip step")]
fn the_differential_allowed_skip_step() -> StepResult<()> {
    push_log("allowed-skip");
    skipped(ALLOWED_SKIP_MESSAGE)
}

/// Fail with a returned error.
#[when("the differential step fails")]
fn the_differential_step_fails() -> Result<(), &'static str> {
    push_log("fail");
    Err(FAILURE_MESSAGE)
}

/// Fail with a panic.
#[when("the differential step panics")]
fn the_differential_step_panics() {
    panic!("{FAILURE_MESSAGE}");
}

/// The handler a missing-fixture step declares.
#[derive(Debug)]
pub(crate) struct DifferentialAbsent;

/// Declare a fixture the scenario never supplies.
#[given("the differential step needs an absent fixture")]
fn the_differential_step_needs_an_absent_fixture(
    #[from(differential_absent)] _absent: &DifferentialAbsent,
) {
}

/// Read what a step's handler wrote to the log, if anything.
///
/// The differential tests derive the expected log from the oracle's executed
/// set by asking this function what each executed handler must have written:
/// the handlers are the same vocabulary the feature names, so the mapping is a
/// fixed table rather than a second interpretation of the run.
pub(crate) fn logged_event(text: &str) -> Option<String> {
    if let Some(entry) = text.strip_prefix("the differential log records ") {
        return Some(entry.to_owned());
    }
    if let Some(rest) = text.strip_prefix("the differential row ") {
        let row = rest.trim_end_matches(" is recorded");
        return Some(format!("row:{row}"));
    }
    if let Some(rest) = text.strip_prefix("the differential value ") {
        let number = rest.trim_end_matches(" is returned");
        return Some(format!("returned:{number}"));
    }
    if text == "the differential skip step" {
        return Some("skip".to_owned());
    }
    if text == "the differential allowed skip step" {
        return Some("allowed-skip".to_owned());
    }
    if text == "the differential step fails" || text == "the differential step panics" {
        return Some("fail".to_owned());
    }
    None
}
