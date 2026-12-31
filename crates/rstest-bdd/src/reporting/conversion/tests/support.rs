//! Shared plan and outcome fixtures for the conversion child tests.
//!
//! Both the policy and failure test modules build the same one-step plan and
//! skipped outcome; keeping them here stops the two files drifting apart.

use crate::{
    StepKeyword,
    runner::{
        ScenarioIdentity,
        ScenarioOutcome,
        ScenarioOutcomeParts,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioSkip,
        ScenarioStatus as RunnerStatus,
        StepOutcome,
    },
};

/// Build a one-step plan whose only invocation is `a calculator`.
pub(super) fn one_step_plan(allow_skipped: bool) -> ScenarioPlan {
    ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
        .at_line(42)
        .allow_skipped(allow_skipped)
        .step_at(StepKeyword::Given, "a calculator", 43)
        .build()
}

/// Build a one-step outcome with a supplied skip record.
pub(super) fn skipped_outcome(plan: &ScenarioPlan, skip: ScenarioSkip) -> ScenarioOutcome {
    ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Skipped,
        steps: vec![StepOutcome::skipped(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
            None,
        )],
        skip: Some(skip),
        failure: None,
        scenario: ScenarioIdentity::of(plan),
    })
}
