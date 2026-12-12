//! Untagged, policy-off coverage for the non-unwinding skip routes.
//!
//! The companion `skip_without_unwinding` binary proves both routes with
//! `fail_on_skipped` enabled and `@allow_skipped`. This binary proves the
//! default policy instead: an untagged skip is recorded without forcing a
//! failure, and it stops both later steps and the scenario body. The
//! `make test-skip-abort` lane runs this binary under `panic = "abort"`, so it
//! must not rely on unwinding or panic deliberately.

use std::sync::atomic::{AtomicBool, Ordering};

use rstest::fixture;
use rstest_bdd::{
    StepResult,
    reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports},
    skipped,
};
use rstest_bdd_macros::{given, scenario};
use serial_test::serial;

/// Set when a step that the skip must stop executes.
static STEP_RAN: AtomicBool = AtomicBool::new(false);

/// Set when a scenario body that the skip must stop executes.
static BODY_RAN: AtomicBool = AtomicBool::new(false);

/// A precondition that always rejects, modelling absent credentials.
fn credentials_absent() -> Result<(), String> { Err("credentials are not configured".to_owned()) }

/// Records execution so the tests can prove the step was skipped.
#[given("a step that records execution")]
fn step_that_records_execution() { STEP_RAN.store(true, Ordering::SeqCst); }

/// Requests a skip through the step's return value.
#[given("a step returns a skip on demand")]
fn step_returns_skip_on_demand() -> StepResult<()> { skipped("permissions denied") }

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "an untagged precondition skip stops the scenario",
    skip_unless = credentials_absent
)]
#[serial(skip_without_unwinding)]
fn untagged_precondition_skips(fail_on_skipped_disabled: FailOnSkippedDisabled) {
    let _ = &fail_on_skipped_disabled;
    BODY_RAN.store(true, Ordering::SeqCst);
}

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "an untagged returned skip stops later steps"
)]
#[serial(skip_without_unwinding)]
fn untagged_returned_skip(fail_on_skipped_disabled: FailOnSkippedDisabled) {
    let _ = &fail_on_skipped_disabled;
    BODY_RAN.store(true, Ordering::SeqCst);
}

/// Disable `fail_on_skipped` for one scenario and restore the ambient policy.
#[derive(Debug)]
struct FailOnSkippedDisabled;

impl FailOnSkippedDisabled {
    /// Disable the process-wide policy for the guard's lifetime.
    fn new() -> Self {
        rstest_bdd::config::set_fail_on_skipped(false);
        Self
    }
}

impl Drop for FailOnSkippedDisabled {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn fail_on_skipped_disabled() -> FailOnSkippedDisabled { FailOnSkippedDisabled::new() }

/// Clear the flags before a scenario call so a stale set cannot pass the test.
fn reset_flags() {
    STEP_RAN.store(false, Ordering::SeqCst);
    BODY_RAN.store(false, Ordering::SeqCst);
}

/// Drain the collector and return its single record, or explain what arrived.
fn only_record(context: &str) -> Result<ScenarioRecord, String> {
    let records = drain_reports();
    let [record] = records.as_slice() else {
        return Err(format!(
            "{context}: expected exactly one scenario record, got {}",
            records.len()
        ));
    };
    Ok(record.clone())
}

/// Assert the recorded status is an untagged skip that does not force failure.
fn assert_untagged_skip(record: &ScenarioRecord, reason: &str, context: &str) {
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "{context}: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some(reason),
        "{context}: the skip reason must survive into the report",
    );
    assert!(
        !details.allow_skipped(),
        "{context}: an untagged scenario must not report @allow_skipped",
    );
    assert!(
        !details.forced_failure(),
        "{context}: with fail_on_skipped off, a skip must not force a failure",
    );
}

/// A rejected precondition stops the first step and the scenario body.
#[test]
#[serial(skip_without_unwinding)]
fn untagged_precondition_skip_stops_steps_and_body() {
    reset_flags();
    let _ = drain_reports();
    untagged_precondition_skips();
    assert!(
        !STEP_RAN.load(Ordering::SeqCst),
        "a rejected precondition must stop the scenario before its first step",
    );
    assert!(
        !BODY_RAN.load(Ordering::SeqCst),
        "a rejected precondition must not run the scenario body",
    );
    let record = only_record("untagged precondition skip").expect("one record");
    assert_untagged_skip(
        &record,
        "credentials are not configured",
        "untagged precondition skip",
    );
}

/// A returned skip stops the steps that follow it and the scenario body.
#[test]
#[serial(skip_without_unwinding)]
fn untagged_returned_skip_stops_later_steps_and_body() {
    reset_flags();
    let _ = drain_reports();
    untagged_returned_skip();
    assert!(
        !STEP_RAN.load(Ordering::SeqCst),
        "a returned skip must stop the steps that follow it",
    );
    assert!(
        !BODY_RAN.load(Ordering::SeqCst),
        "a returned skip must not run the scenario body",
    );
    let record = only_record("untagged returned skip").expect("one record");
    assert_untagged_skip(&record, "permissions denied", "untagged returned skip");
}
