//! The structured terminal outcome of a scenario run.
//!
//! [`ScenarioOutcome`] is opaque: every payload sits behind an accessor and
//! [`ScenarioStatus`] is fieldless, so the representation can move freely.
//! Adding a field to a public struct variant of a `#[non_exhaustive]` enum
//! still breaks every downstream `match` that does not write `..`, which is
//! what this shape exists to avoid.

mod failure;
mod failure_site;
mod skip;
mod step;

pub use failure::{FailureKind, FailureSite, ScenarioFailure};
pub use skip::{ScenarioSkip, SkipPolicyRecord, SkipRecord};
#[cfg(test)]
pub(crate) use step::test_invocation;
pub use step::{StepOutcome, StepStatus, ValueFate};

use crate::runner::source::{ScenarioIdentity, SourceLocation};

/// The terminal status of a scenario run.
///
/// Fieldless and `#[non_exhaustive]`, so it can gain cases without breaking a
/// caller's `match`.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::ScenarioStatus;
///
/// assert_ne!(ScenarioStatus::Passed, ScenarioStatus::Failed);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScenarioStatus {
    /// Every planned step ran and none failed.
    ///
    /// A plan with no invocations is never [`Passed`](Self::Passed): the
    /// assembler reports it as [`Failed`](Self::Failed) carrying an
    /// [`EmptyPlan`](FailureSite::EmptyPlan) failure, because a scenario that
    /// ran no steps proves nothing.
    Passed,
    /// A step requested a skip, or the scenario's precondition rejected it.
    Skipped,
    /// The run did not pass: a step failed, a forced skip failed the suite, or
    /// the plan was empty.
    ///
    /// [`ScenarioOutcome::into_harness_result`] remains the canonical success
    /// test because a permitted skip also reports [`Skipped`](Self::Skipped)
    /// and only the fold applies skip policy.
    Failed,
}

/// The complete terminal outcome of one scenario run.
///
/// A dropped outcome is a silently green scenario, which is why
/// [`into_harness_result`](Self::into_harness_result) — and not
/// [`is_passed`](Self::is_passed) — is the sanctioned success test.
#[must_use = "a dropped outcome is a silently green scenario; see into_harness_result"]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioOutcome {
    /// What the run ended as.
    status: ScenarioStatus,
    /// One entry per planned invocation, in plan order.
    steps: Vec<StepOutcome>,
    /// The terminal skip, when the run skipped.
    skip: Option<ScenarioSkip>,
    /// The failure that ended the run, when one did.
    failure: Option<ScenarioFailure>,
    /// The document the plan came from, carried so a folded failure can name
    /// it even when no step had a location.
    scenario: ScenarioIdentity,
}

/// The fields an outcome is assembled from.
///
/// A struct rather than five positional arguments: the positional form is easy
/// to transpose — a skip passed where a failure belongs has the same type as
/// nothing else in the list — and grouping the parts keeps the constructor
/// small enough for the repository's code-health gate.
#[derive(Debug)]
pub(crate) struct ScenarioOutcomeParts {
    /// What the run ended as.
    pub(crate) status: ScenarioStatus,
    /// One entry per planned invocation, in plan order.
    pub(crate) steps: Vec<StepOutcome>,
    /// The terminal skip, when the run skipped.
    pub(crate) skip: Option<ScenarioSkip>,
    /// The failure that ended the run, when one did.
    pub(crate) failure: Option<ScenarioFailure>,
    /// The document the plan came from.
    pub(crate) scenario: ScenarioIdentity,
}

impl ScenarioOutcome {
    /// Assemble an outcome from its parts.
    ///
    /// The production caller is `engine::policy::assemble`, which builds the
    /// terminal outcome once the step sequence has been driven to its end.
    /// The unit tests construct outcomes directly instead, which is why this
    /// is `pub(crate)` rather than private.
    pub(crate) fn new(parts: ScenarioOutcomeParts) -> Self {
        Self {
            status: parts.status,
            steps: parts.steps,
            skip: parts.skip,
            failure: parts.failure,
            scenario: parts.scenario,
        }
    }

    /// Return the terminal status.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::{ScenarioOutcome, ScenarioStatus};
    /// // Outcomes are produced by the runner.
    /// # let _ = std::marker::PhantomData::<ScenarioOutcome>;
    /// # let _ = ScenarioStatus::Passed;
    /// ```
    #[must_use]
    pub const fn status(&self) -> ScenarioStatus { self.status }

    /// Borrow the per-invocation records, in plan order.
    #[must_use]
    pub fn steps(&self) -> &[StepOutcome] { &self.steps }

    /// Borrow the terminal skip, when the run skipped.
    #[must_use]
    pub const fn skip(&self) -> Option<&ScenarioSkip> { self.skip.as_ref() }

    /// Borrow the failure that ended the run, when one did.
    #[must_use]
    pub const fn failure(&self) -> Option<&ScenarioFailure> { self.failure.as_ref() }

    /// Borrow the frontend's document for this scenario.
    ///
    /// Every outcome carries it, whatever the status, so a caller can name the
    /// document without holding the plan and without reading a path back out
    /// of a runtime error.
    #[must_use]
    pub fn scenario_path(&self) -> &str { self.scenario.path() }

    /// Return the scenario's one-based line, when the plan recorded one.
    #[must_use]
    pub const fn scenario_line(&self) -> Option<u32> { self.scenario.line() }

    /// Borrow the scenario identity the outcome was assembled with.
    ///
    /// Crate-private: conversion uses the private label snapshot it carries to
    /// reject a plan other than the one this outcome executed.
    #[must_use]
    pub(crate) const fn scenario_identity(&self) -> &ScenarioIdentity { &self.scenario }

    /// Borrow the source of the invocation that ended the run.
    ///
    /// This is the step-level identity and nothing else: a failure's own
    /// [`step_source`](ScenarioFailure::step_source), or the skip record's
    /// source. It deliberately does not fall back to the scenario's line, so a
    /// caller cannot mistake one level for the other.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::ScenarioOutcome;
    /// // Outcomes are produced by the runner.
    /// # let _ = std::marker::PhantomData::<ScenarioOutcome>;
    /// ```
    #[must_use]
    pub fn terminal_source(&self) -> Option<&SourceLocation> {
        self.skip
            .as_ref()
            .and_then(ScenarioSkip::source)
            .or_else(|| self.failure.as_ref().and_then(ScenarioFailure::step_source))
    }

    /// Whether the run was a clean pass.
    ///
    /// True only for [`ScenarioStatus::Passed`]. A skip always reports
    /// [`Skipped`](ScenarioStatus::Skipped), so this is `false` for a skip the
    /// suite is content to accept as well as for one policy forces to fail.
    /// Skip policy is deliberately not folded here: the one canonical
    /// [`into_harness_result`](Self::into_harness_result) owns it, and the two
    /// therefore disagree in the permitted-skip case — this returns `false`
    /// while the fold returns `Ok(())`.
    #[must_use]
    pub const fn is_passed(&self) -> bool { matches!(self.status, ScenarioStatus::Passed) }

    /// The one canonical success test.
    ///
    /// Folds `forced_failure` and the empty-plan rule, so a skip the caller is
    /// expected to treat as a failure — and a malformed document that parsed to
    /// no steps at all — cannot report success.
    ///
    /// # Errors
    ///
    /// Returns a [`ScenarioFailure`] whose [`site`](ScenarioFailure::site) is:
    ///
    /// - [`FailureSite::Step`] when a step failed;
    /// - [`FailureSite::ForcedSkip`] when the run skipped and `!allow_skipped && fail_on_skipped`;
    /// - [`FailureSite::EmptyPlan`] when the plan contained no invocations.
    ///
    /// Every variant carries the scenario's identity, and the step and forced
    /// skip variants carry the terminal invocation's location. Both are moved
    /// from this outcome, never rebuilt.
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
    /// assert_eq!(
    ///     failure.scenario_path(),
    ///     "notes/empty.md",
    ///     "the failure must name the scenario's document",
    /// );
    /// ```
    pub fn into_harness_result(self) -> Result<(), ScenarioFailure> {
        let Self {
            status: _,
            steps,
            skip,
            failure,
            scenario,
        } = self;
        let forced = skip.as_ref().is_some_and(ScenarioSkip::forced_failure);
        match crate::runner::engine::fold_kernel::fold_harness_result(
            failure.is_some(),
            steps.len(),
            forced,
        ) {
            crate::runner::engine::fold_kernel::FoldVerdict::ExplicitFailure => {
                let Some(failure) = failure else {
                    unreachable!("the kernel named an explicit failure the outcome did not carry");
                };
                Err(failure)
            }
            crate::runner::engine::fold_kernel::FoldVerdict::EmptyPlan => {
                Err(ScenarioFailure::empty_plan(scenario))
            }
            crate::runner::engine::fold_kernel::FoldVerdict::ForcedSkip => {
                let Some(skip) = skip else {
                    unreachable!("the kernel named a forced skip the outcome did not carry");
                };
                Err(ScenarioFailure::forced_skip(scenario, skip))
            }
            crate::runner::engine::fold_kernel::FoldVerdict::Pass => Ok(()),
        }
    }
}

/// Render the outcome.
///
/// A failed outcome delegates to the failure's own rendering, so the two
/// cannot drift. The failure renders against its own step location when it has
/// one and the scenario path otherwise; neither reads a path back out of a
/// runtime error.
impl std::fmt::Display for ScenarioOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status {
            ScenarioStatus::Passed => write!(f, "scenario passed ({} steps)", self.steps.len()),
            ScenarioStatus::Skipped => {
                let Some(skip) = self.skip.as_ref() else {
                    return f.write_str("scenario skipped");
                };
                let origin = skip
                    .skip_index()
                    .map_or_else(|| "precondition".to_owned(), |at| format!("step {at}"));
                match skip.message() {
                    Some(message) => write!(f, "scenario skipped at {origin}: {message}"),
                    None => write!(f, "scenario skipped at {origin}"),
                }
            }
            ScenarioStatus::Failed => {
                let Some(failure) = self.failure.as_ref() else {
                    return f.write_str("scenario failed");
                };
                f.write_str(&failure.render_with())
            }
        }
    }
}
