//! Extraction and validation of a plan and outcome pair for conversion.
//!
//! [`record_from`](super::record_from) reads the plan and outcome here before
//! the decision kernel runs. Keeping the heap-touching checks in their own
//! module leaves the kernel `Copy`-only, and every check that the plan is the
//! one the outcome executed lives here: the source coordinates, the scenario
//! labels (name, tags, scope, and skip permission), the per-step identity, and
//! the per-step payload labels (docstring and data table) the recorded steps
//! cannot reconstruct. This module is the extraction layer the bounded model
//! checker does not cover; the decision kernel it feeds is proved separately.

use super::{
    ConversionError,
    decision::{FailureShape, OutcomeShape, SkipShape},
};
use crate::runner::{
    FailureKind,
    FailureSite,
    ScenarioFailure,
    ScenarioOutcome,
    ScenarioPlan,
    ScenarioStatus as RunnerStatus,
    StepInvocation,
    StepLabels,
    StepOutcome,
};

/// Check the scenario identity fields both the plan and the outcome carry.
///
/// The path and line are compared first so their existing diagnostics stay
/// stable; the outcome's private label snapshot is then compared with the plan
/// so a same-location plan with a different name, tags, scope, or skip
/// permission is refused rather than relabelling the run. A failure record,
/// when present, must name the same identity as the outcome carrying it.
pub(super) fn validate_identity(
    plan: &ScenarioPlan,
    outcome: &ScenarioOutcome,
) -> Result<(), ConversionError> {
    let identity = outcome.scenario_identity();
    if plan.source() != identity.path() {
        return Err(ConversionError::IdentityMismatch {
            field: "source path",
        });
    }
    if plan.source_line() != identity.line() {
        return Err(ConversionError::IdentityMismatch {
            field: "scenario line",
        });
    }
    if let Some(field) = identity.labels_mismatch(plan) {
        return Err(ConversionError::IdentityMismatch { field });
    }
    if let Some(failure) = outcome.failure()
        && failure.scenario_identity() != identity
    {
        return Err(ConversionError::IdentityMismatch {
            field: "failure scenario identity",
        });
    }
    Ok(())
}

/// Check that every recorded step names the planned invocation at its index.
///
/// The count check alone would accept an outcome produced by a different plan
/// with the same path, line, and step count. Each recorded step carries the
/// index, keyword, text, and source it was recorded against, and the outcome's
/// label snapshot carries the docstring and table those records omit, so all
/// six are compared for every status, not only for a failed one.
pub(super) fn validate_steps(
    plan: &ScenarioPlan,
    outcome: &ScenarioOutcome,
) -> Result<(), ConversionError> {
    if plan.steps().len() != outcome.steps().len() {
        return Err(ConversionError::StepMismatch {
            detail: "outcome step count differs from the plan",
        });
    }
    let Some(labels) = outcome.scenario_identity().labels() else {
        return Err(ConversionError::IdentityMismatch {
            field: "plan identity",
        });
    };
    if labels.steps().len() != plan.steps().len() {
        return Err(ConversionError::StepMismatch {
            detail: "outcome step count differs from the plan",
        });
    }
    for (index, ((invocation, recorded), label)) in plan
        .steps()
        .iter()
        .zip(outcome.steps())
        .zip(labels.steps())
        .enumerate()
    {
        validate_step(index, invocation, recorded, label)?;
    }
    Ok(())
}

/// Check one recorded step against the planned invocation and payload label.
fn validate_step(
    index: usize,
    invocation: &StepInvocation,
    recorded: &StepOutcome,
    label: &StepLabels,
) -> Result<(), ConversionError> {
    if recorded.index() != index {
        return Err(ConversionError::StepMismatch {
            detail: "the recorded step index differs from the plan",
        });
    }
    if recorded.keyword() != invocation.keyword() {
        return Err(ConversionError::StepMismatch {
            detail: "the recorded step keyword differs from the plan",
        });
    }
    if recorded.text() != invocation.text() {
        return Err(ConversionError::StepMismatch {
            detail: "the recorded step text differs from the plan",
        });
    }
    if recorded.source() != invocation.source() {
        return Err(ConversionError::StepMismatch {
            detail: "the recorded step source differs from the plan",
        });
    }
    if label.docstring() != invocation.docstring() {
        return Err(ConversionError::StepMismatch {
            detail: "the recorded step docstring differs from the plan",
        });
    }
    if !label.table_matches(invocation.table()) {
        return Err(ConversionError::StepMismatch {
            detail: "the recorded step table differs from the plan",
        });
    }
    Ok(())
}

/// Reduce a plan and outcome to the `Copy` shape the decision kernel reads.
///
/// No heap collection is cloned or built here: the per-step identities were
/// checked by [`validate_steps`], so the decision only needs the status, the
/// policy flags, the failure site, and the plan's permission and step count.
pub(super) fn outcome_shape(plan: &ScenarioPlan, outcome: &ScenarioOutcome) -> OutcomeShape {
    let step_count = plan.steps().len();
    match outcome.status() {
        RunnerStatus::Passed => OutcomeShape::Passed {
            step_count,
            has_extra_payload: outcome.skip().is_some() || outcome.failure().is_some(),
        },
        RunnerStatus::Skipped => OutcomeShape::Skipped {
            plan_allows_skipped: plan.allow_skipped(),
            skip: outcome
                .skip()
                .map(|skip| SkipShape::new(skip.allow_skipped(), skip.forced_failure())),
        },
        RunnerStatus::Failed => OutcomeShape::Failed {
            plan_allows_skipped: plan.allow_skipped(),
            failure: outcome
                .failure()
                .map(|failure| failure_shape(failure, step_count)),
        },
    }
}

/// Reduce one payload to the decision kernel's failure shape.
fn failure_shape(failure: &ScenarioFailure, step_count: usize) -> FailureShape {
    match failure.site() {
        FailureSite::Step(index) => FailureShape::Step {
            index,
            kind: failure.error().map(FailureKind::of),
            step_count,
        },
        FailureSite::ForcedSkip(_) => FailureShape::ForcedSkip {
            skip: failure
                .skip()
                .map(|skip| SkipShape::new(skip.allow_skipped(), skip.forced_failure())),
        },
        FailureSite::ForcedPreconditionSkip => FailureShape::ForcedPreconditionSkip {
            skip: failure
                .skip()
                .map(|skip| SkipShape::new(skip.allow_skipped(), skip.forced_failure())),
        },
        FailureSite::EmptyPlan => FailureShape::EmptyPlan,
    }
}
