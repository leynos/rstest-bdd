//! Conversion tests for executed-plan identity and step payload labels.
//!
//! A plan paired with an outcome may share the scenario's document and line
//! and still be a different plan. These cases pin that conversion refuses the
//! pair when the name, tags, scope, docstring, or data table differs, and when
//! a failure record names another identity than the outcome carrying it.

use super::{not_found, planned};
use crate::{
    StepKeyword,
    StepLibraryId,
    StepScope,
    reporting::conversion::{ConversionError, record_from},
    runner::{
        ScenarioFailure,
        ScenarioIdentity,
        ScenarioOutcome,
        ScenarioOutcomeParts,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioStatus as RunnerStatus,
        SourceLocation,
        StepInvocation,
        StepOutcome,
    },
};

/// A step-library scope distinct from [`StepScope::global`].
const OTHER_SCOPE: StepScope = StepScope::new(&[StepLibraryId::new("test::other")]);

/// A one-step plan over `invocation`, named `name`, tagged `@paired`.
fn one_step_plan(name: &'static str, invocation: StepInvocation) -> ScenarioPlan {
    ScenarioPlanBuilder::new(name, "spec/cases.toml")
        .at_line(41)
        .tag("@paired")
        .step(invocation)
        .build()
}

/// A passing outcome over `plan`'s single step.
fn passing_outcome(plan: &ScenarioPlan) -> ScenarioOutcome {
    ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![StepOutcome::passed(0, &planned(plan, 0), None)],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(plan),
    })
}

/// A plain invocation at line 100.
fn plain_invocation() -> StepInvocation {
    StepInvocation::new(StepKeyword::Given, "a calculator").at(SourceLocation::new(
        "spec/cases.toml",
        100,
        None,
    ))
}

/// Assert `record_from(paired, outcome)` is an identity mismatch naming `field`.
fn assert_identity_mismatch(paired: &ScenarioPlan, outcome: &ScenarioOutcome, field: &'static str) {
    assert_eq!(
        record_from(paired, outcome),
        Err(ConversionError::IdentityMismatch { field }),
        "a plan differing only in {field} must be refused as an identity mismatch",
    );
}

/// Assert the outcome's plan and a paired plan differ only in `paired`.
fn assert_pair_refused(original: &ScenarioPlan, paired: &ScenarioPlan, expected: ConversionError) {
    let outcome = passing_outcome(original);
    assert_eq!(
        record_from(paired, &outcome),
        Err(expected),
        "a plan differing from the executed plan must be refused",
    );
}

/// A same-location plan with a different scenario name is refused.
#[test]
fn a_different_scenario_name_is_refused() {
    let original = one_step_plan("Add two numbers", plain_invocation());
    let paired = one_step_plan("Subtract two numbers", plain_invocation());
    let outcome = passing_outcome(&original);
    assert_identity_mismatch(&paired, &outcome, "scenario name");
}

/// A same-location plan with different tags is refused.
#[test]
fn different_tags_are_refused() {
    let original = one_step_plan("Add two numbers", plain_invocation());
    let paired = ScenarioPlanBuilder::new("Add two numbers", "spec/cases.toml")
        .at_line(41)
        .tag("@other")
        .step(plain_invocation())
        .build();
    let outcome = passing_outcome(&original);
    assert_identity_mismatch(&paired, &outcome, "scenario tags");
}

/// A same-location plan with a different step-library scope is refused.
#[test]
fn a_different_scope_is_refused() {
    let original = one_step_plan("Add two numbers", plain_invocation());
    let paired = ScenarioPlanBuilder::new("Add two numbers", "spec/cases.toml")
        .at_line(41)
        .tag("@paired")
        .scope(OTHER_SCOPE)
        .step(plain_invocation())
        .build();
    let outcome = passing_outcome(&original);
    assert_identity_mismatch(&paired, &outcome, "scenario scope");
}

/// A same-location plan whose step has a different docstring is refused.
#[test]
fn a_different_step_docstring_is_refused() {
    let original = one_step_plan(
        "Add two numbers",
        plain_invocation().with_docstring("original docstring"),
    );
    let paired = one_step_plan(
        "Add two numbers",
        plain_invocation().with_docstring("different docstring"),
    );
    assert_pair_refused(
        &original,
        &paired,
        ConversionError::StepMismatch {
            detail: "the recorded step docstring differs from the plan",
        },
    );
}

/// A same-location plan whose step has a different data table is refused.
#[test]
fn a_different_step_table_is_refused() {
    let original = one_step_plan(
        "Add two numbers",
        plain_invocation().with_table(vec![vec!["a".into(), "b".into()]]),
    );
    let paired = one_step_plan(
        "Add two numbers",
        plain_invocation().with_table(vec![vec!["a".into(), "c".into()]]),
    );
    assert_pair_refused(
        &original,
        &paired,
        ConversionError::StepMismatch {
            detail: "the recorded step table differs from the plan",
        },
    );
}

/// A failure record naming another identity than its outcome is refused.
#[test]
fn a_failure_with_another_identity_is_refused() {
    let original = one_step_plan("Add two numbers", plain_invocation());
    let other = one_step_plan("Subtract two numbers", plain_invocation());
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: vec![StepOutcome::failed(0, &planned(&original, 0), not_found())],
        skip: None,
        failure: Some(ScenarioFailure::step(
            ScenarioIdentity::of(&other),
            0,
            not_found(),
            None,
        )),
        scenario: ScenarioIdentity::of(&original),
    });
    assert_identity_mismatch(&original, &outcome, "failure scenario identity");
}

/// An identity without a label snapshot matches no plan.
#[test]
fn an_unbound_identity_is_refused() {
    let plan = one_step_plan("Add two numbers", plain_invocation());
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![StepOutcome::passed(0, &planned(&plan, 0), None)],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::new(
            crate::runner::SourcePath::Static("spec/cases.toml"),
            Some(41),
        ),
    });
    assert_identity_mismatch(&plan, &outcome, "plan identity");
}
