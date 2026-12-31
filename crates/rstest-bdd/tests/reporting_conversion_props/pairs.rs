//! Inconsistent pairs the public API permits and the error each must raise.
//!
//! The conversion is public and takes two references, so a caller can pair an
//! outcome with a plan that did not produce it. These generators build pairs
//! that disagree in exactly one way, and the property asserts the conversion
//! refuses each with the matching typed error rather than publishing a record.

use super::spec::{PlanSpec, PolicySpec, Precondition, SOURCES, StepKind, StepShape};

/// Ways a plan and outcome pair can disagree at the public boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InconsistentKind {
    /// The plans name different documents.
    IdentityPath,
    /// The plans name different scenario lines.
    IdentityLine,
    /// The plans have different step counts.
    StepCount,
    /// The plans have the same step count but different failed-step text.
    FailedStepText,
    /// The outcome's skip would be permitted where the paired plan forbids it.
    PolicySkip,
}

/// The error group a [`pair_for`] pair must produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairError {
    /// An identity disagreement.
    Identity,
    /// A step disagreement.
    Step,
    /// A policy disagreement.
    Policy,
}

/// Build a pair of plans whose outcome and paired plan disagree as `kind` says.
pub(crate) fn pair_for(
    kind: InconsistentKind,
    fail_on_skipped: bool,
) -> (PlanSpec, PlanSpec, PolicySpec, PairError) {
    let base = PlanSpec {
        name: "paired plan".to_owned(),
        tags: vec!["@paired".to_owned()],
        source: SOURCES[0],
        scenario_line: Some(41),
        allow_skipped: false,
        precondition: Precondition::None,
        shape: StepShape::LineAndColumn,
        steps: vec![StepKind::Pass],
    };
    match kind {
        InconsistentKind::IdentityPath => {
            let mut other = base.clone();
            other.source = SOURCES[1];
            (
                base,
                other,
                PolicySpec { fail_on_skipped },
                PairError::Identity,
            )
        }
        InconsistentKind::IdentityLine => {
            let mut other = base.clone();
            other.scenario_line = Some(42);
            (
                base,
                other,
                PolicySpec { fail_on_skipped },
                PairError::Identity,
            )
        }
        InconsistentKind::StepCount => {
            let mut other = base.clone();
            other.steps.push(StepKind::Pass);
            (base, other, PolicySpec { fail_on_skipped }, PairError::Step)
        }
        InconsistentKind::FailedStepText => {
            let mut run_plan = base.clone();
            run_plan.steps = vec![StepKind::Assertion];
            let mut other = base;
            other.steps = vec![StepKind::Panic];
            (
                run_plan,
                other,
                PolicySpec { fail_on_skipped },
                PairError::Step,
            )
        }
        InconsistentKind::PolicySkip => {
            // `fail_on_skipped = true` makes a disallowed plan's skip forced,
            // which a paired plan that permits skipping cannot produce.
            let mut run_plan = base.clone();
            run_plan.steps = vec![StepKind::Skip];
            let mut other = base;
            other.allow_skipped = true;
            (
                run_plan,
                other,
                PolicySpec {
                    fail_on_skipped: true,
                },
                PairError::Policy,
            )
        }
    }
}
