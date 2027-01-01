//! Failure classification and the opaque terminal failure record.
//!
//! [`ScenarioFailure`] is opaque: its representation is private and every
//! payload is read through an accessor, so the shape can change without
//! breaking callers. [`FailureSite`] remains the matchable projection, and
//! [`FailureKind`] the stable classification, so a caller that must branch on
//! *why* a run stopped does so without depending on the failure's fields.
//! [`FailureSite`] lives in [`failure_site`](super::failure_site) and is
//! re-exported here.

pub use super::failure_site::FailureSite;
use crate::{
    ExecutionError,
    StepError,
    runner::{
        outcome::ScenarioSkip,
        source::{ScenarioIdentity, SourceLocation},
    },
};

/// A stable projection of a step failure.
///
/// A reporter that must render failures chooses among these rather than
/// matching [`ExecutionError`]'s variants, which are free to grow. This is the
/// difference between extending the error representation and breaking every
/// reporter at once.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::FailureKind;
///
/// let kind = FailureKind::of(&rstest_bdd::execution::ExecutionError::StepNotFound {
///     index: 0,
///     keyword: rstest_bdd::StepKeyword::Given,
///     text: "missing".into(),
///     feature_path: "notes/a.md".into(),
///     scenario_name: "demo".into(),
/// });
/// assert_eq!(kind, FailureKind::Undefined);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FailureKind {
    /// No registered step matched the invocation.
    Undefined,
    /// A required fixture was absent from the context.
    MissingFixture,
    /// The step body returned an error, typically an assertion.
    Assertion,
    /// The step body panicked.
    Panic,
    /// A failure this version does not classify more precisely.
    Other,
    /// The plan contained no invocations, so the run failed without executing
    /// a step.
    ///
    /// This is not a projection of an [`ExecutionError`]: it is a fact about
    /// the plan itself, carried as a failure so a reporter can distinguish an
    /// empty plan from an unclassified step failure with no terminal
    /// coordinates.
    EmptyPlan,
}

impl FailureKind {
    /// Project an [`ExecutionError`] onto its classification.
    ///
    /// Total because of the trailing wildcard arm below, not because of
    /// `#[non_exhaustive]`: that attribute is declared on `ExecutionError` in
    /// this same crate, where it does not restrict matching, and the compiler
    /// would otherwise require every variant to be named here. The wildcard is
    /// what makes an unrecognized — or newly added — variant classify silently
    /// as [`Other`](Self::Other). A variant that deserves its own
    /// classification therefore has to be added to this match deliberately;
    /// nothing will fail to compile if it is not.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::FailureKind;
    ///
    /// let kind = FailureKind::of(&rstest_bdd::execution::ExecutionError::Skip { message: None });
    /// assert_eq!(kind, FailureKind::Other);
    /// ```
    #[must_use]
    pub fn of(error: &ExecutionError) -> Self {
        match error {
            ExecutionError::StepNotFound { .. } => Self::Undefined,
            ExecutionError::MissingFixtures(_) => Self::MissingFixture,
            ExecutionError::HandlerFailed { error, .. } => match error.as_ref() {
                StepError::MissingFixture { .. } => Self::MissingFixture,
                StepError::ExecutionError { .. } => Self::Assertion,
                StepError::PanicError { .. } => Self::Panic,
                // Generated wrappers and the execution boundary both map
                // this variant to `ExecutionError::Skip` before it can reach
                // this arm, so a `HandlerFailed` carrying one is unclassified
                // rather than a failure mode of its own.
                StepError::Skipped { .. } => Self::Other,
            },
            _ => Self::Other,
        }
    }
}

/// The failure that ended a scenario run, with its site and identity together.
///
/// Produced by
/// [`into_harness_result`](crate::runner::ScenarioOutcome::into_harness_result),
/// whose error type this is. A runner run itself reports
/// [`Skipped`](crate::runner::ScenarioStatus::Skipped) rather than failing:
/// whether a skip should fail a suite is a caller's policy decision, and the
/// fold is where that decision is made once.
///
/// The type is opaque: a step failure carries the frontend's location for the
/// step that stopped the run, a forced skip carries the skip record, and every
/// failure carries the scenario's own document. All of those are read through
/// accessors, and [`site`](Self::site) is the projection a caller matches on.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{
///     StepContext,
///     runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario},
/// };
///
/// let mut ctx = StepContext::default();
/// let plan = ScenarioPlanBuilder::new("empty", "notes/empty.md").build();
/// let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
/// let failure = outcome
///     .into_harness_result()
///     .expect_err("an empty plan must not fold to a pass");
/// assert!(
///     failure.error().is_none(),
///     "an empty-plan failure carries no step error",
/// );
/// assert_eq!(
///     format!("{:?}", failure.site()),
///     "EmptyPlan",
///     "the empty plan must project to the empty-plan site",
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioFailure {
    /// The document the scenario came from.
    scenario: ScenarioIdentity,
    /// What ended the run, and the payload that belongs to it.
    repr: Box<FailureRepr>,
}

/// The private representation behind [`ScenarioFailure`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum FailureRepr {
    /// The invocation at `index` ended the run.
    Step {
        /// Zero-based index of the failing invocation.
        index: usize,
        /// The error that ended the run.
        error: ExecutionError,
        /// Where the frontend wrote the failing invocation.
        source: Option<SourceLocation>,
    },
    /// The run skipped, and policy converts that skip into a failure.
    ForcedSkip(ScenarioSkip),
    /// The scenario's precondition rejected it, and skip policy converts that
    /// precondition skip into a failure.
    ForcedPreconditionSkip(ScenarioSkip),
    /// The plan contained no invocations.
    EmptyPlan,
}

impl ScenarioFailure {
    /// Build a step failure.
    ///
    /// Every field is a parameter, including the source, so a constructor
    /// cannot silently omit the frontend's location: an absent location is a
    /// visible `None` at the call site rather than a default inside the type.
    #[must_use]
    pub(crate) fn step(
        scenario: ScenarioIdentity,
        index: usize,
        error: ExecutionError,
        source: Option<SourceLocation>,
    ) -> Self {
        Self {
            scenario,
            repr: Box::new(FailureRepr::Step {
                index,
                error,
                source,
            }),
        }
    }

    /// Build the failure a forced skip folds to.
    ///
    /// A skip whose origin is a precondition carries no step index and folds
    /// to [`FailureSite::ForcedPreconditionSkip`]; a skip requested by a step
    /// at index `i` folds to [`FailureSite::ForcedSkip`].
    #[must_use]
    pub(crate) fn forced_skip(scenario: ScenarioIdentity, skip: ScenarioSkip) -> Self {
        let repr = if skip.is_precondition() {
            FailureRepr::ForcedPreconditionSkip(skip)
        } else {
            FailureRepr::ForcedSkip(skip)
        };
        Self {
            scenario,
            repr: Box::new(repr),
        }
    }

    /// Build the failure an empty plan folds to.
    #[must_use]
    pub(crate) fn empty_plan(scenario: ScenarioIdentity) -> Self {
        Self {
            scenario,
            repr: Box::new(FailureRepr::EmptyPlan),
        }
    }

    /// Render this failure against its own step location or scenario path.
    ///
    /// The single place this type's failure wording lives; [`Display`] and
    /// [`ScenarioOutcome`](crate::runner::ScenarioOutcome)'s `Display` both
    /// delegate here, so the two cannot drift. The path is the failing step's
    /// when the frontend supplied one and the scenario's otherwise. The runtime
    /// error's own `feature_path` is never consulted: reading a source back out
    /// of an error is what ADR-0018 forbids.
    ///
    /// The `match` is exhaustive rather than carrying a wildcard arm. Adding a
    /// variant is meant to stop the build here, so that the new variant gets a
    /// rendering worded for it rather than a generic line nobody chose.
    ///
    /// [`Display`]: std::fmt::Display
    pub(super) fn render_with(&self) -> String {
        match self.repr.as_ref() {
            FailureRepr::Step {
                index,
                error,
                source,
            } => {
                let path = source
                    .as_ref()
                    .map_or_else(|| self.scenario.path(), SourceLocation::path);
                let rendered = crate::localization::render_or_fallback(|loader| {
                    error.format_with_loader_at(loader, Some(path))
                });
                format!("scenario failed at step {index}: {rendered}")
            }
            FailureRepr::ForcedSkip(skip) => {
                format!("scenario failed: skipped at step {}", skip.at())
            }
            FailureRepr::ForcedPreconditionSkip(_) => {
                "scenario failed: skipped by its precondition".to_owned()
            }
            FailureRepr::EmptyPlan => "scenario failed: the plan contained no steps".to_owned(),
        }
    }

    /// Project this failure onto its site.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{
    ///     StepContext,
    ///     runner::{FailureSite, ScenarioPlanBuilder, ScenarioScope, run_scenario},
    /// };
    ///
    /// let mut ctx = StepContext::default();
    /// let plan = ScenarioPlanBuilder::new("empty", "notes/empty.md").build();
    /// let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
    /// let failure = outcome
    ///     .into_harness_result()
    ///     .expect_err("an empty plan must not fold to a pass");
    /// assert_eq!(
    ///     failure.site(),
    ///     FailureSite::EmptyPlan,
    ///     "an empty plan must project to the empty-plan site",
    /// );
    /// ```
    #[must_use]
    pub fn site(&self) -> FailureSite {
        match self.repr.as_ref() {
            FailureRepr::Step { index, .. } => FailureSite::Step(*index),
            FailureRepr::ForcedSkip(skip) => FailureSite::ForcedSkip(skip.at()),
            FailureRepr::ForcedPreconditionSkip(_) => FailureSite::ForcedPreconditionSkip,
            FailureRepr::EmptyPlan => FailureSite::EmptyPlan,
        }
    }

    /// Borrow the step error, when this is a step failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{
    ///     StepContext,
    ///     runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario},
    /// };
    ///
    /// let mut ctx = StepContext::default();
    /// let plan = ScenarioPlanBuilder::new("empty", "notes/empty.md").build();
    /// let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
    /// let failure = outcome
    ///     .into_harness_result()
    ///     .expect_err("an empty plan must not fold to a pass");
    /// assert!(
    ///     failure.error().is_none(),
    ///     "an empty-plan failure carries no step error",
    /// );
    /// ```
    #[must_use]
    pub fn error(&self) -> Option<&ExecutionError> {
        match self.repr.as_ref() {
            FailureRepr::Step { error, .. } => Some(error),
            _ => None,
        }
    }

    /// Borrow the skip record, when this is a forced skip.
    ///
    /// A forced skip carries the whole [`ScenarioSkip`], so a caller does not
    /// have to rescan the outcome's steps and recompute the policy.
    #[must_use]
    pub fn skip(&self) -> Option<&ScenarioSkip> {
        match self.repr.as_ref() {
            FailureRepr::ForcedSkip(skip) | FailureRepr::ForcedPreconditionSkip(skip) => Some(skip),
            _ => None,
        }
    }

    /// Borrow the failing or skipping invocation's location.
    ///
    /// The step-level identity: a step failure reports the frontend's location
    /// for the step that failed, a forced skip reports the skipping step's, and
    /// an empty plan reports `None` because no invocation exists. The scenario
    /// line is never returned here; read it with
    /// [`scenario_line`](Self::scenario_line).
    #[must_use]
    pub fn step_source(&self) -> Option<&SourceLocation> {
        match self.repr.as_ref() {
            FailureRepr::Step { source, .. } => source.as_ref(),
            FailureRepr::ForcedSkip(skip) | FailureRepr::ForcedPreconditionSkip(skip) => {
                skip.source()
            }
            FailureRepr::EmptyPlan => None,
        }
    }

    /// Borrow the document the scenario came from.
    #[must_use]
    pub fn scenario_path(&self) -> &str { self.scenario.path() }

    /// Return the scenario's one-based line, when the plan recorded one.
    #[must_use]
    pub const fn scenario_line(&self) -> Option<u32> { self.scenario.line() }

    /// Borrow the scenario identity the failure was built with.
    ///
    /// Crate-private: conversion checks that the failure names the same
    /// executed plan as the outcome carrying it.
    #[must_use]
    pub(crate) const fn scenario_identity(&self) -> &ScenarioIdentity { &self.scenario }
}

/// Render the failure.
///
/// This is the error type of the canonical
/// [`into_harness_result`](crate::runner::ScenarioOutcome::into_harness_result),
/// so it is what a caller's own failure message will most often format.
impl std::fmt::Display for ScenarioFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render_with())
    }
}

/// The failure as an error source.
///
/// A step failure's cause is the [`ExecutionError`] that ended the run, so it
/// is exposed as the source; a forced skip and an empty plan have no cause to
/// name. [`EmptyPlan`](FailureSite::EmptyPlan) is a fact about the plan rather
/// than a defect to unwrap, and a forced skip's cause is the skip itself, which
/// is not an `Error`.
impl std::error::Error for ScenarioFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self.repr.as_ref() {
            FailureRepr::Step { error, .. } => Some(error),
            _ => None,
        }
    }
}
