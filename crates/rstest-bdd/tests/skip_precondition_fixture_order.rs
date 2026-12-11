//! Regression coverage for `skip_unless` ordering against generated fixtures.
//!
//! The predicate is evaluated before the generated fixture prelude, so a
//! rejected precondition records a skip even when a fixture would return an
//! error. A passing predicate leaves the fixture error to propagate.

use rstest::fixture;
use rstest_bdd::reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports};
use rstest_bdd_macros::{given, scenario};
use serial_test::serial;

/// A fixture that fails before the scenario body can run.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn unavailable_resource() -> Result<u8, String> { Err("fixture failed".to_owned()) }

/// A predicate that rejects the scenario.
fn precondition_rejected() -> Result<(), String> { Err("precondition rejected".to_owned()) }

/// A predicate that accepts the scenario.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the predicate must have the `fn() -> Result<(), E>` shape"
)]
fn precondition_passed() -> Result<(), String> { Ok(()) }

/// A step that must not run when the predicate rejects or the fixture fails.
#[given("a step that must never run")]
fn step_that_must_never_run() {
    panic!("the fixture-ordering regression must not run a step");
}

#[scenario(
    path = "tests/features/skip_precondition_fixture_order.feature",
    name = "a rejecting predicate is evaluated before a failing fixture",
    skip_unless = precondition_rejected
)]
#[serial(skip_precondition_fixture_order)]
fn rejecting_predicate_skips_before_fixture(
    unavailable_resource: Result<u8, String>,
) -> Result<(), String> {
    Ok(())
}

#[scenario(
    path = "tests/features/skip_precondition_fixture_order.feature",
    name = "a passing predicate still propagates a failing fixture",
    skip_unless = precondition_passed
)]
#[ignore = "the manual regression drives this failing fixture through its result"]
#[serial(skip_precondition_fixture_order)]
fn passing_predicate_propagates_fixture_error(
    unavailable_resource: Result<u8, String>,
) -> Result<(), String> {
    Ok(())
}

/// Drain the collector and return its single record, or explain what arrived.
fn only_record(context: &str) -> ScenarioRecord {
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!(
            "{context}: expected exactly one scenario record, got {}",
            records.len()
        );
    };
    record.clone()
}

/// A rejected predicate returns before the fixture error and records a skip.
#[test]
#[serial(skip_precondition_fixture_order)]
fn rejecting_predicate_records_a_skip_before_the_fixture_error() {
    let _ = drain_reports();
    let result = rejecting_predicate_skips_before_fixture();
    assert!(
        result.is_ok(),
        "a rejected precondition must return before the failing fixture: {result:?}",
    );
    let record = only_record("rejecting precondition");
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "rejecting precondition: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some("precondition rejected"),
        "the predicate's Display text must become the skip reason",
    );
}

/// A passing predicate leaves the fixture error to propagate.
#[test]
#[serial(skip_precondition_fixture_order)]
fn passing_predicate_propagates_the_fixture_error() {
    let _ = drain_reports();
    let result = passing_predicate_propagates_fixture_error();
    assert_eq!(
        result,
        Err("fixture failed".to_owned()),
        "a passing predicate must leave the fixture error to propagate",
    );
    assert!(
        drain_reports().is_empty(),
        "a fixture error before the report guard must not record a scenario",
    );
}
