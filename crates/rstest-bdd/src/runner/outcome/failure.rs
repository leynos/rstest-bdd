//! Failure classification and the opaque terminal failure record.
//!
//! [`ScenarioFailure`] is opaque: its representation is private and every
//! payload is read through an accessor, so the shape can change without
//! breaking callers. [`FailureSite`] remains the matchable projection, and
//! [`FailureKind`] the stable classification, so a caller that must branch on
//! *why* a run stopped does so without depending on the failure's fields.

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
    /// A step argument supplied by the frontend could not be decoded.
    Argument,
    /// The step body panicked.
    Panic,
    /// A failure this version does not classify more precisely.
    Other,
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
                StepError::DocStringDecode { .. } => Self::Argument,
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

/// Where a terminal failure occurred.
///
/// A projection of [`ScenarioFailure`] for callers that want the site alone.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::FailureSite;
///
/// assert_eq!(FailureSite::Step(2), FailureSite::Step(2));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FailureSite {
    /// The invocation at this zero-based index ended the run.
    Step(usize),
    /// The run skipped, and skip policy converts that skip into a failure.
    ForcedSkip(usize),
    /// The plan contained no invocations, so there was nothing to run.
    ///
    /// A dynamic frontend's parser can emit an empty plan from a malformed
    /// document. Treating that as a pass would be the canonical false green,
    /// so the canonical fold rejects it.
    EmptyPlan,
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
        /// Where the frontend wrote the failing step's DocString, when present.
        argument_source: Option<SourceLocation>,
    },
    /// The run skipped, and policy converts that skip into a failure.
    ForcedSkip(ScenarioSkip),
    /// The plan contained no invocations.
    EmptyPlan,
}

impl ScenarioFailure {
    /// Build a step failure.
    ///
    /// Every field is a parameter, including the source, so a constructor
    /// cannot silently omit the frontend's location: an absent location is a
    /// visible `None` at the call site rather than a default inside the type.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn step(
        scenario: ScenarioIdentity,
        index: usize,
        error: ExecutionError,
        source: Option<SourceLocation>,
    ) -> Self {
        Self::step_with_argument_source(scenario, index, error, source, None)
    }

    /// Build a step failure that also carries the supplied DocString's
    /// location, keeping the invocation and argument identities distinct.
    #[must_use]
    pub(crate) fn step_with_argument_source(
        scenario: ScenarioIdentity,
        index: usize,
        error: ExecutionError,
        source: Option<SourceLocation>,
        argument_source: Option<SourceLocation>,
    ) -> Self {
        Self {
            scenario,
            repr: Box::new(FailureRepr::Step {
                index,
                error,
                source,
                argument_source,
            }),
        }
    }

    /// Build the failure a forced skip folds to.
    #[must_use]
    pub(crate) fn forced_skip(scenario: ScenarioIdentity, skip: ScenarioSkip) -> Self {
        Self {
            scenario,
            repr: Box::new(FailureRepr::ForcedSkip(skip)),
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
                argument_source,
            } => {
                let _ = (source, argument_source);
                let path = self
                    .diagnostic_source()
                    .map_or_else(|| self.scenario.path(), SourceLocation::path);
                let rendered = crate::localization::render_or_fallback(|loader| {
                    error.format_with_loader_at(loader, Some(path))
                });
                format!("scenario failed at step {index}: {rendered}")
            }
            FailureRepr::ForcedSkip(skip) => {
                format!("scenario failed: skipped at step {}", skip.at())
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
            FailureRepr::ForcedSkip(skip) => Some(skip),
            _ => None,
        }
    }

    /// Borrow the failing or skipping invocation's location.
    ///
    /// The step-level identity: a step failure reports the frontend's location
    /// for the step that failed, a forced skip reports the skipping step's, and
    /// an empty plan reports `None` because no invocation exists. The scenario
    /// line is never returned here; read it with
    /// [`scenario_line`](Self::scenario_line). Selecting a diagnostic through
    /// [`diagnostic_source`](Self::diagnostic_source) never overwrites this
    /// identity.
    #[must_use]
    pub fn step_source(&self) -> Option<&SourceLocation> {
        match self.repr.as_ref() {
            FailureRepr::Step { source, .. } => source.as_ref(),
            FailureRepr::ForcedSkip(skip) => skip.source(),
            FailureRepr::EmptyPlan => None,
        }
    }

    /// Borrow the supplied DocString's location for this step failure.
    ///
    /// Returns the argument source regardless of failure kind; a failure caused
    /// by something other than the argument still has the DocString's location
    /// inspectable.
    #[must_use]
    pub fn argument_source(&self) -> Option<&SourceLocation> {
        match self.repr.as_ref() {
            FailureRepr::Step { argument_source, .. } => argument_source.as_ref(),
            _ => None,
        }
    }

    /// Select the location a diagnostic for this failure should report.
    ///
    /// A conversion failure reports the DocString's opening location when the
    /// frontend supplied one; every other failure, and a conversion failure
    /// without an argument location, reports the invocation location. This is a
    /// selection only: [`step_source`](Self::step_source) and
    /// [`argument_source`](Self::argument_source) keep both identities.
    #[must_use]
    pub fn diagnostic_source(&self) -> Option<&SourceLocation> {
        match self.repr.as_ref() {
            FailureRepr::Step {
                error,
                source,
                argument_source,
                ..
            } => {
                let is_argument_failure = matches!(
                    error,
                    ExecutionError::HandlerFailed { error, .. }
                        if matches!(error.as_ref(), StepError::DocStringDecode { .. })
                );
                if is_argument_failure {
                    argument_source.as_ref().or(source.as_ref())
                } else {
                    source.as_ref().or(argument_source.as_ref())
                }
            }
            FailureRepr::ForcedSkip(skip) => skip.source(),
            FailureRepr::EmptyPlan => None,
        }
    }

    /// Borrow the document the scenario came from.
    #[must_use]
    pub fn scenario_path(&self) -> &str { self.scenario.path() }

    /// Return the scenario's one-based line, when the plan recorded one.
    #[must_use]
    pub const fn scenario_line(&self) -> Option<u32> { self.scenario.line() }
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
