//! The one-way conversion from a runner outcome to a reporting record.
//!
//! The arrow points this way and no other way. [`crate::runner`] is the
//! canonical outcome model and knows nothing about reporters; this module is
//! the only place the two meet. The generated-test bridge and the
//! reporter-facing tests call [`record_from`], so there is one production
//! projection from a plan and its outcome to the record the writers consume.
//!
//! # What conversion establishes
//!
//! A converted record is a total projection of a supported runner outcome:
//! a pass, a permitted skip, an ordinary skip that policy forces to fail, a
//! step that failed, a precondition skip, and an empty plan all yield a
//! record. The plan and outcome must be the executed pair: conversion checks
//! the source coordinates, the scenario labels the outcome's identity snapshot
//! carries (name, tags, scope, and skip permission), every recorded step's
//! identity, and the
//! step payload labels (docstring and table) that the recorded steps cannot
//! reconstruct. An outcome paired with a different plan at the same path and
//! line is refused rather than relabelled. The status and policy decision is
//! the heap-free kernel in `decision`, which Kani explores symbolically; this
//! module extracts its `Copy` inputs through `validate` and builds the record
//! from the runner's payloads. The runner is authoritative for status, the
//! forced-failure consequence, terminal source, and failure kind; the plan is
//! authoritative for the scenario's name, path, optional line, tags,
//! step-library scope, and its own `allow_skipped` permission. The runner's
//! effective skip permission folds in the ambient `fail_on_skipped` setting,
//! so copying it into a report would make a record's `allow_skipped` change
//! with process configuration rather than with the scenario.
//!
//! # The empty plan is never a pass
//!
//! The runner assembles an empty plan as
//! [`crate::runner::ScenarioStatus::Failed`] carrying a
//! [`FailureSite::EmptyPlan`](crate::runner::FailureSite::EmptyPlan) failure,
//! and conversion turns that into a failed record. A zero-step *passing*
//! outcome can still be built by hand, and conversion refuses it with
//! [`ConversionError::EmptyPlan`] rather than degrading to `Passed`, which is
//! the canonical false green one layer up from where the fold already prevents
//! it.
//!
//! # Why the conversion takes a plan as well as an outcome
//!
//! A [`ScenarioOutcome`] exposes the scenario's source coordinates — its path
//! and optional declared line — while the name, tags, and step-library scope
//! are labels rather than coordinates and stay on the plan. The outcome also
//! carries a private snapshot of those labels and of each step's docstring and
//! table, so the conversion can reject a plan other than the one the run
//! executed instead of silently relabelling it. The conversion copies the
//! labels from the plan and takes the identity-bearing fields from the
//! outcome, then checks that the two agree wherever both carry a fact.
//! Mismatched pairs are rejected with a typed error.

use self::{
    decision::{Decision, decide},
    validate::{outcome_shape, validate_identity, validate_steps},
};
use crate::{
    reporting::{
        FailedScenario,
        ScenarioMetadata,
        ScenarioRecord,
        ScenarioStatus,
        SkippedScenario,
    },
    runner::{ScenarioOutcome, ScenarioPlan},
};

mod decision;
mod validate;

/// A plan and outcome pair that has no `reporting` representation.
///
/// Each variant names a way a pair can fail to be a faithful record: a
/// false-success shape the reporter must not publish, or a mismatch that
/// would let one run's label stand in for another's.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConversionError {
    /// The run passed with no planned steps; an empty plan never appears as a
    /// pass.
    EmptyPlan,
    /// The plan's name, path, declared line, tags, scope, or skip permission
    /// do not match the outcome's identity. The runner takes the plan as
    /// canonical, so this means the caller paired an outcome with a different
    /// plan.
    IdentityMismatch {
        /// Human-readable description of the field that disagreed.
        field: &'static str,
    },
    /// The outcome's skip policy record contradicts the plan's own
    /// `allow_skipped` flag and the recorded policy.
    PolicyMismatch {
        /// Description of the inconsistent policy relationship.
        detail: &'static str,
    },
    /// The outcome's step count or step identity does not match the plan.
    StepMismatch {
        /// Description of the mismatch.
        detail: &'static str,
    },
    /// A skip status carried no skip record, or a skip record carried a
    /// policy the runner cannot produce.
    InconsistentSkip {
        /// Description of the inconsistency.
        detail: &'static str,
    },
    /// A failed status carried no failure record.
    InconsistentFailure {
        /// Description of the inconsistency.
        detail: &'static str,
    },
    /// A pass carried a skip or failure payload, or the status and payloads
    /// otherwise disagree.
    InconsistentStatus {
        /// Description of the inconsistency.
        detail: &'static str,
    },
}

impl ConversionError {
    /// A short, stable description of why the pair was rejected.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        match self {
            Self::EmptyPlan => "an empty plan never converts to a passing record",
            Self::IdentityMismatch { field } => field,
            Self::PolicyMismatch { detail }
            | Self::StepMismatch { detail }
            | Self::InconsistentSkip { detail }
            | Self::InconsistentFailure { detail }
            | Self::InconsistentStatus { detail } => detail,
        }
    }
}

impl std::fmt::Display for ConversionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyPlan => f.write_str("empty plans never convert to a passing record"),
            Self::IdentityMismatch { field } => {
                write!(f, "plan and outcome identity disagree on {field}")
            }
            Self::PolicyMismatch { detail }
            | Self::StepMismatch { detail }
            | Self::InconsistentSkip { detail }
            | Self::InconsistentFailure { detail }
            | Self::InconsistentStatus { detail } => f.write_str(detail),
        }
    }
}

impl std::error::Error for ConversionError {}

/// Convert a plan and its outcome into the record the reporting pipeline takes.
///
/// The plan supplies the scenario's name, path, optional declared line, tags,
/// and scope; the outcome supplies the status, skip or failure payload, and
/// terminal coordinates. The pair is validated before any record is built, so
/// a mismatched or contradictory pair yields a [`ConversionError`] rather
/// than a record that could be published as a false success.
///
/// # Errors
///
/// Returns a [`ConversionError`] when:
///
/// - the run passed with no planned steps ([`ConversionError::EmptyPlan`]);
/// - the plan and outcome disagree on the scenario's path, line, name, tags, scope, or skip
///   permission, or the failure record names another identity
///   ([`ConversionError::IdentityMismatch`]);
/// - the outcome records a different number of steps, or any recorded step's index, keyword, text,
///   source, docstring, or table differs from the planned invocation at that position
///   ([`ConversionError::StepMismatch`]);
/// - a skip, failure, or pass carries a payload its status contradicts
///   ([`ConversionError::InconsistentSkip`], [`ConversionError::InconsistentFailure`],
///   [`ConversionError::InconsistentStatus`], [`ConversionError::PolicyMismatch`]).
///
/// # Examples
///
/// ```
/// use rstest_bdd::{
///     StepContext,
///     StepKeyword,
///     reporting::{ScenarioStatus as ReportStatus, conversion::record_from},
///     runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario},
/// };
///
/// let mut ctx = StepContext::default();
/// let plan = ScenarioPlanBuilder::new("demo", "spec/cases.toml")
///     .at_line(4)
///     .tag("@smoke")
///     .step_at(StepKeyword::Given, "an undefined step", 6)
///     .build();
/// let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
/// let record = record_from(&plan, &outcome).expect("a failed run converts");
/// assert_eq!(record.scenario_name(), "demo");
/// assert_eq!(record.feature_path(), "spec/cases.toml");
/// assert!(matches!(record.status(), ReportStatus::Failed(_)));
/// ```
pub fn record_from(
    plan: &ScenarioPlan,
    outcome: &ScenarioOutcome,
) -> Result<ScenarioRecord, ConversionError> {
    validate_identity(plan, outcome)?;
    validate_steps(plan, outcome)?;
    let status = match decide(outcome_shape(plan, outcome))? {
        Decision::Passed => ScenarioStatus::Passed,
        Decision::Skipped {
            allow_skipped,
            forced_failure,
        } => {
            let skip = outcome.skip().ok_or(ConversionError::InconsistentSkip {
                detail: "a skipped outcome carries no skip record",
            })?;
            let mut details = SkippedScenario::new(
                skip.message().map(str::to_owned),
                allow_skipped,
                forced_failure,
            );
            if let Some(source) = skip.source() {
                details = details.with_terminal(source.path(), source.line(), source.column());
            }
            ScenarioStatus::Skipped(details)
        }
        Decision::Failed { kind } => {
            let failure = outcome
                .failure()
                .ok_or(ConversionError::InconsistentFailure {
                    detail: "a failed outcome carries no failure record",
                })?;
            let mut details = FailedScenario::new(kind)
                .with_scenario(failure.scenario_path(), failure.scenario_line());
            if let Some(source) = failure.step_source() {
                details = details.with_terminal(source.path(), source.line(), source.column());
            }
            ScenarioStatus::Failed(details)
        }
    };
    let metadata = ScenarioMetadata::new(
        plan.source(),
        plan.name(),
        plan.source_line().unwrap_or(1),
        plan.tags().map(str::to_owned).collect::<Vec<_>>(),
    );
    let metadata = if plan.source_line().is_some() {
        metadata
    } else {
        metadata.without_line()
    }
    .with_scope(plan.scope());
    Ok(ScenarioRecord::from_metadata(metadata, status))
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod kani;
