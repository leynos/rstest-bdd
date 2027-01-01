//! An empty generated scenario must publish its failure and fail the harness.
//!
//! A feature file can declare a scenario with no steps, which the parser
//! accepts and the macro expands into a plan with no invocations. The report
//! guard would otherwise publish the assembled `EmptyPlan` failure while the
//! generated test returned successfully, leaving a green test beside a failed
//! record. Both the blocking and awaited drivers must publish exactly one
//! failed record and then panic with the empty-plan diagnostic.

use std::panic::{AssertUnwindSafe, catch_unwind};

use rstest_bdd::{
    panic_message,
    reporting::{self, ScenarioRecord, ScenarioStatus},
    runner::FailureKind,
};
use rstest_bdd_macros::{given, scenario};
use serial_test::serial;

/// Scenario name for the blocking driver.
const BLOCKING: &str = "Blocking scenario with no steps fails";
/// Scenario name for the awaited driver.
const AWAITED: &str = "Awaited scenario with no steps fails";
/// The document holding the empty scenarios.
const FEATURE_PATH: &str = "tests/features/empty_scenario_failure.feature";

/// A registered step so this test crate has a non-empty step registry.
///
/// The empty scenarios intentionally declare no steps, and the compile-time
/// validator warns when a crate that expands a scenario has no definitions at
/// all. This probe keeps that expansion warning-free without adding a step to
/// either scenario.
#[given("an empty-scenario registry probe step")]
fn registry_probe_step() {}

#[scenario(
    path = "tests/features/empty_scenario_failure.feature",
    name = "Blocking scenario with no steps fails"
)]
#[ignore = "driven by a_blocking_empty_scenario_fails_the_harness_after_publishing"]
fn blocking_empty_scenario() {}

#[scenario(
    path = "tests/features/empty_scenario_failure.feature",
    name = "Awaited scenario with no steps fails"
)]
#[tokio::test(flavor = "current_thread")]
#[ignore = "driven by an_awaited_empty_scenario_fails_the_harness_after_publishing"]
async fn awaited_empty_scenario() {}

/// Drain the published records belonging to one scenario name.
fn records_named(name: &str) -> Vec<ScenarioRecord> {
    reporting::drain()
        .into_iter()
        .filter(|record| record.scenario_name() == name)
        .collect()
}

/// Assert that one empty scenario panics after publishing one failed record.
fn assert_empty_scenario_fails(name: &str, run: impl FnOnce()) {
    let _ = reporting::drain();
    let result = catch_unwind(AssertUnwindSafe(run));
    let Err(payload) = result else {
        panic!("{name}: an empty scenario must fail the harness");
    };
    let message = panic_message(payload.as_ref());
    assert!(
        message.contains("the plan contained no steps"),
        "{name}: the panic must carry the empty-plan diagnostic: {message}",
    );
    assert!(
        message.contains(name),
        "{name}: the panic must name the scenario: {message}",
    );
    let records = records_named(name);
    assert_eq!(
        records.len(),
        1,
        "{name}: an empty scenario must publish exactly one record",
    );
    let Some(record) = records.first() else {
        panic!("{name}: the published record must exist");
    };
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!(
            "{name}: an empty scenario must publish a failure, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.kind(),
        FailureKind::EmptyPlan,
        "{name}: the failure kind must be EmptyPlan",
    );
    assert_eq!(
        details.scenario_path(),
        Some(FEATURE_PATH),
        "{name}: the failure must keep the scenario document",
    );
    assert_eq!(
        details.terminal_path(),
        None,
        "{name}: an empty plan has no terminal coordinates",
    );
}

/// A blocking scenario with no steps fails the harness after publishing.
#[test]
#[serial(empty_scenario)]
fn a_blocking_empty_scenario_fails_the_harness_after_publishing() {
    assert_empty_scenario_fails(BLOCKING, blocking_empty_scenario);
}

/// An awaited scenario with no steps fails the harness after publishing.
#[test]
#[serial(empty_scenario)]
fn an_awaited_empty_scenario_fails_the_harness_after_publishing() {
    assert_empty_scenario_fails(AWAITED, awaited_empty_scenario);
}
