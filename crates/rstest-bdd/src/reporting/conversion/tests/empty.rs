//! Conversion tests for empty plans, including an empty plan whose
//! precondition rejected it.
//!
//! Kept in a child module so the failure tests stay inside the repository's
//! line budget. Both cases pin the same rule: a plan with no steps is an
//! `EmptyPlan` failure, whatever terminal event it also carried.

use crate::{
    StepContext,
    reporting::{ScenarioStatus, conversion::record_from},
    runner::{
        FailureKind,
        ScenarioFailure,
        ScenarioIdentity,
        ScenarioOutcome,
        ScenarioOutcomeParts,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus as RunnerStatus,
        precondition_skip,
    },
};

/// An empty-plan failure converts to a failure with no terminal coordinates.
#[test]
fn an_empty_plan_failure_converts_without_a_terminal() {
    let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md").build();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: Vec::new(),
        skip: None,
        failure: Some(ScenarioFailure::empty_plan(ScenarioIdentity::of(&plan))),
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("an empty-plan failure converts");
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!("expected a failure; got {:?}", record.status());
    };
    assert_eq!(details.kind(), FailureKind::EmptyPlan);
    assert_eq!(details.terminal_path(), None);
    assert_eq!(details.terminal_line(), None);
}

/// An empty plan rejected by a precondition is an empty-plan failure, never a
/// skip record.
///
/// The runner's `assemble` gives the empty-plan rule precedence over the
/// precondition terminal, so the pair reaching conversion is a failed empty
/// plan. The conversion must keep that shape rather than accepting an empty
/// skipped outcome for a plan with no steps.
#[test]
fn an_empty_precondition_plan_converts_as_an_empty_plan_failure() {
    let plan = ScenarioPlanBuilder::new("Empty precondition", "notes/arithmetic.md").build();
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
    let outcome = precondition_skip(&plan, scope, Some("gate closed".into()));
    assert_eq!(
        outcome.status(),
        RunnerStatus::Failed,
        "an empty plan rejected by its precondition must assemble as a failure",
    );

    let record = record_from(&plan, &outcome).expect("an empty plan failure converts");
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!("expected a failure; got {:?}", record.status());
    };
    assert_eq!(details.kind(), FailureKind::EmptyPlan);
    assert_eq!(details.terminal_path(), None);
}
