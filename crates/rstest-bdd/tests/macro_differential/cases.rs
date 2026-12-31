//! Case drivers and described plans for the macro differential checks.
//!
//! Each generated scenario is described as a plan of step kinds and
//! coordinates. The drivers run a callable scenario under an explicit
//! `fail_on_skipped` policy and a value fixture state, then hand back the
//! exit status, the published record and the action log the handlers wrote so
//! the oracle assertions in `props.rs` and `harness_and_suites.rs` can compare
//! them with the prediction.

use std::panic::{AssertUnwindSafe, catch_unwind};

use rstest_bdd::{
    StepKeyword,
    reporting::{ScenarioRecord, drain},
};

use super::{
    oracle_text,
    sequence::{Kind, located::Shape},
};

/// Run one callable scenario under its policy and return its record.
pub(super) fn run_case(
    run: fn(),
    scenario_name: &str,
    fail_on_skipped: bool,
    value: Option<usize>,
) -> (bool, ScenarioRecord) {
    let _ = drain();
    crate::steps::clear_value();
    if let Some(value) = value {
        crate::steps::set_value(value);
    }
    crate::steps::replace_log(&[]);
    let guard = PolicyGuard::new(fail_on_skipped);
    let panicked = catch_unwind(AssertUnwindSafe(run)).is_err();
    drop(guard);
    crate::steps::clear_value();
    let records = drain();
    let mut matching: Vec<ScenarioRecord> = records
        .into_iter()
        .filter(|record| record.scenario_name() == scenario_name)
        .collect();
    let Some(record) = matching.pop() else {
        panic!("expected a record for `{scenario_name}` but none was published");
    };
    (panicked, record)
}

/// Override `fail_on_skipped` for one case and restore the ambient policy.
struct PolicyGuard;

impl PolicyGuard {
    fn new(enabled: bool) -> Self {
        rstest_bdd::config::set_fail_on_skipped(enabled);
        Self
    }
}

impl Drop for PolicyGuard {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

/// A step in a described plan, carrying its own text.
fn step(kind: Kind, keyword: StepKeyword, text: &str) -> oracle_text::TextStep {
    oracle_text::TextStep {
        kind,
        keyword,
        text: text.to_owned(),
        shape: Shape::LineAndColumn,
    }
}

/// The value-return scenario's described plan.
pub(super) fn value_plan() -> Vec<oracle_text::TextStep> {
    vec![
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log is empty",
        ),
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log records given",
        ),
        step(
            Kind::ReturnValue,
            StepKeyword::When,
            "the differential value 7 is returned",
        ),
        step(
            Kind::Pass,
            StepKeyword::Then,
            "the differential log is [given, returned:7]",
        ),
    ]
}

/// The rule scenario's described plan: two background steps then the scenario.
pub(super) fn rule_plan() -> Vec<oracle_text::TextStep> {
    vec![
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log is empty",
        ),
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log records ruled",
        ),
        step(
            Kind::Pass,
            StepKeyword::Then,
            "the differential log is [ruled]",
        ),
    ]
}

/// The failing scenario's described plan.
pub(super) fn failing_plan() -> Vec<oracle_text::TextStep> {
    vec![
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log is empty",
        ),
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log records before-failure",
        ),
        step(
            Kind::HandlerError,
            StepKeyword::When,
            "the differential step fails",
        ),
    ]
}

/// The allowed-skip scenario's described plan.
pub(super) fn allowed_skip_plan() -> Vec<oracle_text::TextStep> {
    vec![
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log is empty",
        ),
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log records before-skip",
        ),
        step(
            Kind::Skip,
            StepKeyword::Given,
            "the differential allowed skip step",
        ),
    ]
}

/// The unattributed-skip scenario's described plan.
pub(super) fn unattributed_skip_plan() -> Vec<oracle_text::TextStep> {
    vec![
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log is empty",
        ),
        step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log records before-skip",
        ),
        step(Kind::Skip, StepKeyword::Given, "the differential skip step"),
    ]
}
