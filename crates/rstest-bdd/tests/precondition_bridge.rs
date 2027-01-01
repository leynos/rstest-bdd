//! Bridge tests for `finish_precondition` diagnostics and publication.
//!
//! The generated `skip_unless` bridge publishes the converted record and then
//! panics when the fold rejects the outcome. These cases pin that an empty plan
//! publishes an `EmptyPlan` failure and panics with the empty-plan diagnostic,
//! not the `fail_on_skipped` skip message, while a forced precondition skip
//! keeps the skip message and its forced-failure record.

use std::panic::{AssertUnwindSafe, catch_unwind};

use rstest_bdd::{
    __macro_support::finish_precondition,
    StepKeyword,
    reporting::{ScenarioStatus, drain as drain_reports},
    runner::{FailureKind, ScenarioPlanBuilder},
};
use serial_test::serial;

/// Enable `fail_on_skipped` for the guard's lifetime and restore the ambient
/// policy on drop.
struct FailOnSkippedEnabled;

impl FailOnSkippedEnabled {
    /// Enable the process-wide policy for the guard's lifetime.
    fn new() -> Self {
        rstest_bdd::config::set_fail_on_skipped(true);
        Self
    }
}

impl Drop for FailOnSkippedEnabled {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

/// Extract the panic payload as text.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        return (*message).to_owned();
    }
    panic!("the panic payload must be a string");
}

/// An empty plan rejected by its precondition publishes an `EmptyPlan` failure
/// and panics with the empty-plan diagnostic, even when skipping is allowed.
#[test]
#[serial(precondition_bridge)]
fn an_empty_plan_reports_the_empty_plan_failure() {
    let _ = drain_reports();
    let plan = ScenarioPlanBuilder::new("Empty precondition", "spec/cases.toml")
        .at_line(40)
        .allow_skipped(true)
        .build();
    let result = catch_unwind(AssertUnwindSafe(|| {
        finish_precondition(&plan, Some("gate closed".to_owned()));
    }));
    let Err(payload) = result else {
        panic!("an empty plan must panic after publishing its failure");
    };
    let message = panic_message(payload.as_ref());
    assert!(
        message.contains("the plan contained no steps"),
        "the empty-plan diagnostic must name the empty plan: {message}",
    );
    assert!(
        !message.contains("fail_on_skipped"),
        "an empty plan must not be reported as a fail_on_skipped skip: {message}",
    );
    assert!(
        message.contains("spec/cases.toml") && message.contains("Empty precondition"),
        "the diagnostic must name the feature and scenario: {message}",
    );
    let records = drain_reports();
    assert_eq!(
        records.len(),
        1,
        "the bridge must publish exactly one record"
    );
    let Some(record) = records.first() else {
        panic!("the published record must exist");
    };
    assert_eq!(record.scenario_name(), "Empty precondition");
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!(
            "an empty plan must publish a failure, got {:?}",
            record.status()
        );
    };
    assert_eq!(details.kind(), FailureKind::EmptyPlan);
    assert_eq!(details.scenario_path(), Some("spec/cases.toml"));
    assert_eq!(details.scenario_line(), Some(40));
    assert_eq!(details.terminal_path(), None);
}

/// A forced precondition skip keeps the `fail_on_skipped` diagnostic and
/// publishes a forced-failure skip record.
#[test]
#[serial(precondition_bridge)]
fn a_forced_precondition_skip_reports_fail_on_skipped() {
    let _guard = FailOnSkippedEnabled::new();
    let _ = drain_reports();
    let plan = ScenarioPlanBuilder::new("Forced precondition", "spec/cases.toml")
        .at_line(40)
        .step_at(StepKeyword::Given, "a step", 42)
        .build();
    let result = catch_unwind(AssertUnwindSafe(|| {
        finish_precondition(&plan, Some("gate closed".to_owned()));
    }));
    let Err(payload) = result else {
        panic!("a forced precondition skip must panic after publishing its skip");
    };
    let message = panic_message(payload.as_ref());
    assert!(
        message.contains("Scenario skipped with fail_on_skipped enabled: gate closed"),
        "a forced skip must keep the fail_on_skipped diagnostic: {message}",
    );
    let records = drain_reports();
    assert_eq!(
        records.len(),
        1,
        "the bridge must publish exactly one record"
    );
    let Some(record) = records.first() else {
        panic!("the published record must exist");
    };
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "a forced skip must publish a skip, got {:?}",
            record.status()
        );
    };
    assert!(
        details.forced_failure(),
        "the skip must record the forced-failure consequence"
    );
}
