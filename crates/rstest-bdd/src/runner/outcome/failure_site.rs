//! Where a terminal failure occurred, split from the failure record.
//!
//! [`FailureSite`] is the matchable projection of [`super::ScenarioFailure`]
//! and is documented beside it; the two stay in separate files only to keep
//! each module within the repository's source budget.

/// Where a terminal failure occurred.
///
/// A projection of [`super::ScenarioFailure`] for callers that want the site alone.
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
    ///
    /// Carries the zero-based index of the step that requested the skip; a
    /// precondition skip uses [`ForcedPreconditionSkip`](Self::ForcedPreconditionSkip).
    ForcedSkip(usize),
    /// The scenario's precondition rejected it before any step ran, and skip
    /// policy converts that precondition skip into a failure.
    ///
    /// No step index is reported, because no invocation ran; an index would
    /// fabricate a position the plan never had.
    ForcedPreconditionSkip,
    /// The plan contained no invocations, so there was nothing to run.
    ///
    /// A dynamic frontend's parser can emit an empty plan from a malformed
    /// document. Treating that as a pass would be the canonical false green,
    /// so the canonical fold rejects it.
    EmptyPlan,
}
