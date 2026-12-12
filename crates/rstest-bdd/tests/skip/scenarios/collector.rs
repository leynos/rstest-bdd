//! Skip collector assertions.

use rstest_bdd::{
    assert_scenario_skipped,
    reporting::{ScenarioStatus, drain as drain_reports},
};
use serial_test::serial;

use super::{
    FailOnSkippedGuard,
    allowed_skip,
    allowed_skip_without_message,
    assert_feature_path_suffix,
    disallowed_skip,
    precondition_skip_allowed,
    precondition_skip_disallowed,
    returned_skip_disallowed,
    scenario_passes_without_skip,
};

#[test]
#[serial(skip_reporting)]
fn collector_records_allowed_skip_metadata() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    allowed_skip();
    drop(guard);
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single skip record");
    };
    assert_feature_path_suffix(record.feature_path(), "tests/features/skip.feature");
    assert_eq!(record.scenario_name(), "allowed skip");
    let details = assert_scenario_skipped!(
        record.status(),
        message = "skip requested for coverage",
        allow_skipped = true,
        forced_failure = false,
    );
    assert_eq!(details.message(), Some("skip requested for coverage"));
}

#[test]
#[serial(skip_reporting)]
fn collector_marks_forced_failure_skips() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    let result = std::panic::catch_unwind(disallowed_skip);
    drop(guard);
    assert!(result.is_err(), "disallowed skip should panic");
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single skip record");
    };
    let details = assert_scenario_skipped!(
        record.status(),
        message = "skip requested for coverage",
        allow_skipped = false,
        forced_failure = true,
    );
    assert_eq!(details.message(), Some("skip requested for coverage"));
}

/// Run a disallowed skip scenario and assert its recorded forced failure.
///
/// Returns an error when the scenario did not record exactly one skip; the
/// calling test supplies its own failure context.
fn assert_forced_skip(scenario: fn(), expected_message: &str) -> Result<(), String> {
    let _ = drain_reports();
    let result = std::panic::catch_unwind(scenario);
    assert!(
        result.is_err(),
        "a disallowed skip should panic under fail_on_skipped",
    );
    let records = drain_reports();
    let [record] = records.as_slice() else {
        return Err(format!(
            "expected a single skip record for '{expected_message}', got {}",
            records.len()
        ));
    };
    let details = assert_scenario_skipped!(
        record.status(),
        message = expected_message,
        allow_skipped = false,
        forced_failure = true,
    );
    assert_eq!(
        details.message(),
        Some(expected_message),
        "the recorded skip reason must equal the expected reason",
    );
    Ok(())
}

/// A precondition skip without `@allow_skipped` is recorded and forced.
#[test]
#[serial(skip_reporting)]
fn collector_marks_precondition_forced_failure() {
    assert_forced_skip(precondition_skip_disallowed, "precondition gate closed")
        .expect("a disallowed precondition skip must record one skip");
}

/// A precondition skip carrying `@allow_skipped` stays permitted.
#[test]
#[serial(skip_reporting)]
fn collector_allows_precondition_skip_when_tagged() {
    let _ = drain_reports();
    precondition_skip_allowed();
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single allowed precondition skip record");
    };
    let details = assert_scenario_skipped!(
        record.status(),
        message = "precondition gate closed",
        allow_skipped = true,
        forced_failure = false,
    );
    assert_eq!(
        details.message(),
        Some("precondition gate closed"),
        "the recorded skip reason must equal the expected reason",
    );
}

/// A returned skip without `@allow_skipped` is recorded and forced.
#[test]
#[serial(skip_reporting)]
fn collector_marks_returned_skip_forced_failure() {
    assert_forced_skip(returned_skip_disallowed, "step returned a skip")
        .expect("a disallowed returned skip must record one skip");
}

#[test]
#[serial(skip_reporting)]
fn collector_records_passed_scenarios() {
    let _ = drain_reports();
    scenario_passes_without_skip();
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single pass record");
    };
    assert_feature_path_suffix(record.feature_path(), "tests/features/reporting.feature");
    assert_eq!(record.scenario_name(), "scenario passes");
    assert!(matches!(record.status(), ScenarioStatus::Passed));
}

#[test]
#[serial(skip_reporting)]
fn collector_records_skips_without_message() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    allowed_skip_without_message();
    drop(guard);
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single skip record without message");
    };
    let details = assert_scenario_skipped!(
        record.status(),
        message_absent = true,
        allow_skipped = true,
        forced_failure = false,
    );
    assert_eq!(details.message(), None);
}
