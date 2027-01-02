//! Conversion tests for executed-plan identity and step payload labels.
//!
//! A plan paired with an outcome may share the scenario's document and line
//! and still be a different plan. These cases pin that conversion refuses the
//! pair when the name, tags, scope, docstring, or data table differs, and when
//! a failure record names another identity than the outcome carrying it.

use super::{not_found, planned};
use crate::{
    StepContext,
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
        ScenarioScope,
        ScenarioStatus as RunnerStatus,
        SourceLocation,
        StepInvocation,
        StepOutcome,
        precondition_skip,
    },
};

/// A step-library scope distinct from [`StepScope::global`].
const OTHER_SCOPE: StepScope = StepScope::new(&[StepLibraryId::new("test::other")]);

/// A one-step plan at line 41 over `invocation`, with the given labels.
fn plan_with(
    name: &'static str,
    tags: &[&'static str],
    scope: StepScope,
    invocation: StepInvocation,
) -> ScenarioPlan {
    let mut builder = ScenarioPlanBuilder::new(name, "spec/cases.toml")
        .at_line(41)
        .scope(scope);
    for tag in tags {
        builder = builder.tag(*tag);
    }
    builder.step(invocation).build()
}

/// A one-step plan over `invocation`, named `name`, tagged `@paired`.
fn one_step_plan(name: &'static str, invocation: StepInvocation) -> ScenarioPlan {
    plan_with(name, &["@paired"], StepScope::global(), invocation)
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

/// A same-location plan differing in labels or step payloads is refused.
#[test]
fn same_location_label_differences_are_refused() {
    let original_plain = || one_step_plan("Add two numbers", plain_invocation());
    let cases: Vec<(ScenarioPlan, ScenarioPlan, ConversionError)> = vec![
        (
            original_plain(),
            one_step_plan("Subtract two numbers", plain_invocation()),
            ConversionError::IdentityMismatch {
                field: "scenario name",
            },
        ),
        (
            original_plain(),
            plan_with(
                "Add two numbers",
                &["@other"],
                StepScope::global(),
                plain_invocation(),
            ),
            ConversionError::IdentityMismatch {
                field: "scenario tags",
            },
        ),
        (
            original_plain(),
            plan_with(
                "Add two numbers",
                &["@paired"],
                OTHER_SCOPE,
                plain_invocation(),
            ),
            ConversionError::IdentityMismatch {
                field: "scenario scope",
            },
        ),
        (
            one_step_plan(
                "Add two numbers",
                plain_invocation().with_docstring("original docstring"),
            ),
            one_step_plan(
                "Add two numbers",
                plain_invocation().with_docstring("different docstring"),
            ),
            ConversionError::StepMismatch {
                detail: "the recorded step docstring differs from the plan",
            },
        ),
        (
            one_step_plan(
                "Add two numbers",
                plain_invocation().with_table(vec![vec!["a".into(), "b".into()]]),
            ),
            one_step_plan(
                "Add two numbers",
                plain_invocation().with_table(vec![vec!["a".into(), "c".into()]]),
            ),
            ConversionError::StepMismatch {
                detail: "the recorded step table differs from the plan",
            },
        ),
    ];
    for (original, paired, expected) in cases {
        assert_pair_refused(&original, &paired, expected);
    }
}

/// A same-location plan with the other skip permission cannot relabel a
/// permitted skip, even when the outcome's effective permission is permissive.
///
/// With `fail_on_skipped` off, a plan that forbids skipping still produces an
/// outcome whose effective permission is `true`, so policy alone cannot tell
/// it apart from a plan that permits skipping. The executed plan's permission
/// is therefore part of its identity.
#[test]
fn a_plan_with_the_other_skip_permission_is_refused() {
    let plan = ScenarioPlanBuilder::new("Add two numbers", "spec/cases.toml")
        .at_line(41)
        .tag("@paired")
        .step(plain_invocation())
        .build();
    let paired = ScenarioPlanBuilder::new("Add two numbers", "spec/cases.toml")
        .at_line(41)
        .tag("@paired")
        .allow_skipped(true)
        .step(plain_invocation())
        .build();
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
    let outcome = precondition_skip(&plan, scope, Some("gate closed".to_owned()));
    assert_identity_mismatch(&paired, &outcome, "scenario allow_skipped");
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
