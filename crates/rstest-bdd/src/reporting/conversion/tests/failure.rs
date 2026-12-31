//! Conversion tests for failure kinds, terminal coordinates, and identity.
//!
//! Split from the policy tests so each file stays inside the repository's
//! line budget. Every case pins the exact record or [`ConversionError`] that
//! the production conversion produces.

use super::{
    first_step,
    not_found,
    plan,
    support::{one_step_plan, skipped_outcome},
};
use crate::{
    StepKeyword,
    execution::ExecutionError,
    reporting::{
        ScenarioStatus,
        conversion::{ConversionError, record_from},
    },
    runner::{
        FailureKind,
        ScenarioFailure,
        ScenarioIdentity,
        ScenarioOutcome,
        ScenarioOutcomeParts,
        ScenarioPlanBuilder,
        ScenarioSkip,
        ScenarioStatus as RunnerStatus,
        SkipPolicyRecord,
        SkipRecord,
        SourceLocation,
        StepOutcome,
    },
};

/// A skip's terminal invocation coordinates survive the crossing.
#[test]
fn a_skip_carries_its_terminal_coordinates() {
    let plan = one_step_plan(true);
    let source = SourceLocation::new("spec/cases.toml", 7, Some(3));
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: Some("pending".into()),
            source: Some(source),
        },
        SkipPolicyRecord {
            allow_skipped: true,
            forced_failure: false,
        },
    );
    let outcome = skipped_outcome(&plan, skip);

    let record = record_from(&plan, &outcome).expect("a located skip converts");
    let ScenarioStatus::Skipped(stored) = record.status() else {
        panic!("expected a skip; got {:?}", record.status());
    };
    assert_eq!(stored.terminal_path(), Some("spec/cases.toml"));
    assert_eq!(stored.terminal_line(), Some(7));
    assert_eq!(stored.terminal_column(), Some(3));
}

/// A step failure carries its kind, scenario identity, and terminal coordinates.
#[test]
fn a_step_failure_carries_identity_and_terminal_coordinates() {
    let plan = one_step_plan(false);
    let source = SourceLocation::new("notes/arithmetic.md", 43, Some(5));
    let error = not_found();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: vec![StepOutcome::failed(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", Some(&source)),
            error.clone(),
        )],
        skip: None,
        failure: Some(ScenarioFailure::step(
            ScenarioIdentity::of(&plan),
            0,
            error,
            Some(source),
        )),
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("a step failure converts");
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!("expected a failure; got {:?}", record.status());
    };
    assert_eq!(details.kind(), FailureKind::Undefined);
    assert_eq!(details.scenario_path(), Some("notes/arithmetic.md"));
    assert_eq!(details.scenario_line(), Some(42));
    assert_eq!(details.terminal_path(), Some("notes/arithmetic.md"));
    assert_eq!(details.terminal_line(), Some(43));
    assert_eq!(details.terminal_column(), Some(5));
}

/// Each `ExecutionError` class maps to the documented failure kind.
#[test]
fn step_failure_kinds_map_from_the_error() {
    let cases: Vec<(ExecutionError, FailureKind)> = vec![
        (not_found(), FailureKind::Undefined),
        (
            ExecutionError::StepAmbiguous {
                message: "ambiguous".into(),
            },
            FailureKind::Other,
        ),
    ];
    for (error, expected) in cases {
        let plan = one_step_plan(false);
        let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
            status: RunnerStatus::Failed,
            steps: vec![StepOutcome::failed(
                0,
                &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
                error.clone(),
            )],
            skip: None,
            failure: Some(ScenarioFailure::step(
                ScenarioIdentity::of(&plan),
                0,
                error,
                None,
            )),
            scenario: ScenarioIdentity::of(&plan),
        });
        let record = record_from(&plan, &outcome).expect("a step failure converts");
        let ScenarioStatus::Failed(details) = record.status() else {
            panic!("expected a failure; got {:?}", record.status());
        };
        assert_eq!(details.kind(), expected, "unexpected kind for the error");
    }
}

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
    assert_eq!(details.kind(), FailureKind::Other);
    assert_eq!(details.terminal_path(), None);
    assert_eq!(details.terminal_line(), None);
}

/// A forced-step-skip failure converts to `Failed` with `Other`, keeping the
/// skip's terminal location.
#[test]
fn a_forced_skip_failure_converts_with_its_terminal() {
    let plan = one_step_plan(false);
    let source = SourceLocation::new("notes/arithmetic.md", 43, Some(2));
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: Some("pending".into()),
            source: Some(source),
        },
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: true,
        },
    );
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: vec![StepOutcome::skipped(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
            Some("pending".into()),
        )],
        skip: None,
        failure: Some(ScenarioFailure::forced_skip(
            ScenarioIdentity::of(&plan),
            skip,
        )),
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("a forced skip failure converts");
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!("expected a failure; got {:?}", record.status());
    };
    assert_eq!(details.kind(), FailureKind::Other);
    assert_eq!(details.terminal_path(), Some("notes/arithmetic.md"));
    assert_eq!(details.terminal_line(), Some(43));
    assert_eq!(details.terminal_column(), Some(2));
}

/// A forced precondition-skip failure converts to `Failed` with no terminal.
#[test]
fn a_forced_precondition_skip_failure_converts_without_a_terminal() {
    let plan = one_step_plan(false);
    let skip = ScenarioSkip::precondition(
        Some("gate closed".into()),
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: true,
        },
    );
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: vec![StepOutcome::bypassed(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
        )],
        skip: None,
        failure: Some(ScenarioFailure::forced_skip(
            ScenarioIdentity::of(&plan),
            skip,
        )),
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("a forced precondition skip converts");
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!("expected a failure; got {:?}", record.status());
    };
    assert_eq!(details.kind(), FailureKind::Other);
    assert_eq!(details.terminal_path(), None);
}

/// The outcome a forced-skip failure is built over: a failed status over one
/// skipped step, whose failure is the forced fold of `skip`.
fn forced_skip_failure_outcome(
    plan: &crate::runner::ScenarioPlan,
    skip: ScenarioSkip,
) -> ScenarioOutcome {
    ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: vec![StepOutcome::skipped(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
            None,
        )],
        skip: None,
        failure: Some(ScenarioFailure::forced_skip(
            ScenarioIdentity::of(plan),
            skip,
        )),
        scenario: ScenarioIdentity::of(plan),
    })
}

/// A plan that permits skipping cannot produce a forced-skip failure.
#[test]
fn a_forced_skip_failure_under_a_permissive_plan_is_rejected() {
    let plan = one_step_plan(true);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: None,
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: true,
        },
    );
    let outcome = forced_skip_failure_outcome(&plan, skip);

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::PolicyMismatch { .. })
        ),
        "a permitting plan cannot produce a forced-skip failure",
    );
}

/// A plan whose step count differs from the outcome's is rejected.
#[test]
fn a_step_count_mismatch_is_rejected() {
    let plan = plan();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![first_step()],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::StepMismatch { .. })
        ),
        "an outcome with fewer steps than the plan must not convert",
    );
}

/// A failure whose step index is outside the plan is rejected.
#[test]
fn a_failing_step_index_outside_the_plan_is_rejected() {
    let plan = one_step_plan(false);
    let error = not_found();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: vec![StepOutcome::failed(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
            error.clone(),
        )],
        skip: None,
        failure: Some(ScenarioFailure::step(
            ScenarioIdentity::of(&plan),
            7,
            error,
            None,
        )),
        scenario: ScenarioIdentity::of(&plan),
    });

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::StepMismatch { .. })
        ),
        "a failure index outside the plan must not convert",
    );
}

/// An outcome whose status and payload contradict each other is rejected as
/// inconsistent rather than converted.
#[test]
fn a_pass_with_a_skip_payload_is_rejected() {
    let plan = one_step_plan(false);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: None,
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: true,
            forced_failure: false,
        },
    );
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![StepOutcome::passed(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
            None,
        )],
        skip: Some(skip),
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::InconsistentStatus { .. })
        ),
        "a passing outcome must not carry a skip payload",
    );
}

/// The plan's step-library scope reaches the converted record.
#[test]
fn the_plans_scope_reaches_the_record() {
    use crate::registry::{GLOBAL_STEP_LIBRARY, StepLibraryId, StepScope};

    static LIBS: [StepLibraryId; 2] = [GLOBAL_STEP_LIBRARY, StepLibraryId::new("spec::lib")];
    let scope = StepScope::new(&LIBS);
    let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
        .at_line(42)
        .scope(scope)
        .step_at(StepKeyword::Given, "a calculator", 43)
        .build();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![StepOutcome::passed(
            0,
            &crate::runner::test_invocation(StepKeyword::Given, "a calculator", None),
            None,
        )],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("a scoped pass converts");
    assert_eq!(
        record.scope(),
        scope,
        "the plan's scope must reach the record"
    );
}
