//! Stable failure classification and site projections.
//!
//! Split from `failure.rs` so the failure record keeps its own documentation
//! while staying inside the repository's line budget. [`FailureKind`] is the
//! stable classification and [`FailureSite`] the matchable site projection, so
//! a caller that must branch on *why* a run stopped does so without depending
//! on the opaque failure's fields.

use crate::{ExecutionError, StepError};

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
/// A projection of [`ScenarioFailure`](super::ScenarioFailure) for callers that
/// want the site alone.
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
