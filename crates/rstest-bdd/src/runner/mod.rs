//! Parser-neutral scenario plans, outcomes, and the runners that execute them.
//!
//! A caller builds a [`ScenarioPlan`] — a name, tags, a source identity, and an
//! ordered list of step invocations — and hands it to a runner to obtain a
//! structured terminal [`ScenarioOutcome`]. Nothing in this module knows what a
//! `.feature` file is: the plan is built by whatever frontend parsed the source
//! text, and the runtime executes the same step definitions that the Gherkin
//! macros execute today.
//!
//! The module is deliberately free of `gherkin`, Markdown, Trymark, process,
//! snapshot, and reporter types, so a non-Gherkin frontend can keep its own
//! source paths and line numbers all the way into the outcome.
//!
//! # Building a plan
//!
//! ```
//! use rstest_bdd::{StepKeyword, runner::ScenarioPlanBuilder};
//!
//! let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
//!     .at_line(42)
//!     .step_at(StepKeyword::Given, "a calculator", 43)
//!     .step_at(StepKeyword::When, "I add 2 and 2", 44)
//!     .step_at(StepKeyword::Then, "the result is 4", 45)
//!     .build();
//!
//! assert_eq!(plan.name(), "Add two numbers");
//! assert_eq!(plan.steps().len(), 3);
//! let first = plan.steps().first().expect("three steps were added");
//! assert_eq!(first.source().map(|s| s.line()), Some(43));
//! ```

mod engine;
mod outcome;
mod plan;
mod plan_labels;
mod source;

#[cfg(test)]
mod tests;

pub(crate) mod scope;
pub(crate) use engine::{SkipPolicy, assemble};
pub(crate) use outcome::ScenarioOutcomeParts;
#[cfg(test)]
pub(crate) use outcome::test_invocation;
pub use outcome::{
    FailureKind,
    FailureSite,
    ScenarioFailure,
    ScenarioOutcome,
    ScenarioSkip,
    ScenarioStatus,
    SkipPolicyRecord,
    SkipRecord,
    StepOutcome,
    StepStatus,
    ValueFate,
};
pub use plan::{ScenarioPlan, StepInvocation, builder::ScenarioPlanBuilder};
pub(crate) use plan_labels::StepLabels;
pub use scope::{NoHooks, ScenarioScope};
pub(crate) use source::ScenarioIdentity;

/// Build the identity of `plan` for in-crate bridges outside the runner.
pub(crate) fn scenario_identity(plan: &ScenarioPlan) -> ScenarioIdentity {
    ScenarioIdentity::of(plan)
}
pub use source::{SourceLocation, SourcePath};

/// Execute a plan synchronously and return its terminal outcome.
///
/// A failing step becomes part of the returned outcome. A value whose
/// destructor panics during cleanup is caught and logged as a warning rather
/// than returned: `ScenarioOutcome` carries exactly one failure channel
/// ([`failure`](ScenarioOutcome::failure) / `into_harness_result`), and a
/// second one would leave a caller unable to tell which failure was primary.
/// That is why `cleanup_error` was dropped — see D2 option (ii) and D13. A
/// *permitted* skip is reported as [`ScenarioStatus::Skipped`] rather than as a
/// failure, because whether a skip should fail a suite is the caller's policy
/// decision and [`ScenarioOutcome::into_harness_result`] is where it is made.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{
///     StepContext,
///     StepKeyword,
///     runner::{ScenarioPlanBuilder, ScenarioScope, ScenarioStatus, run_scenario},
/// };
///
/// let mut ctx = StepContext::default();
/// let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
///     .step_at(StepKeyword::Given, "an undefined step", 3)
///     .build();
/// let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx));
///
/// // No step definition is registered in this doctest, so the run stops at the
/// // first invocation rather than unwinding.
/// assert_eq!(outcome.status(), ScenarioStatus::Failed);
/// ```
pub fn run_scenario<H>(
    plan: &ScenarioPlan,
    mut scope: ScenarioScope<'_, '_, H>,
) -> ScenarioOutcome {
    run_scenario_in_scope(plan, &mut scope)
}

/// Drive `plan` synchronously with a scope the caller keeps alive.
///
/// The bridge used by generated scenario tests holds the scope across the
/// user's scenario body, so a step-returned override lives exactly as long as
/// it did before the macro cutover. The scope still owns cleanup: it runs when
/// the caller drops the scope, not when this function returns.
pub(crate) fn run_scenario_in_scope<H>(
    plan: &ScenarioPlan,
    scope: &mut ScenarioScope<'_, '_, H>,
) -> ScenarioOutcome {
    let (fail_on_skipped, ctx) = scope.split();
    engine::drive_sync::drive(plan, ctx, fail_on_skipped)
}

/// Execute a plan asynchronously and return its terminal outcome.
///
/// The asynchronous counterpart of [`run_scenario`], with the same contract for
/// everything a caller can observe: a failing step becomes part of the returned
/// outcome rather than unwinding, a permitted skip is reported as
/// [`ScenarioStatus::Skipped`] rather than as a failure, and
/// [`ScenarioOutcome::into_harness_result`] makes the policy decision about
/// whether a skip should fail a suite. For a plan whose every step definition is
/// registered in [`StepExecutionMode::Both`](crate::StepExecutionMode::Both),
/// the two runners produce equal outcomes; that is INV-5, and it is what
/// `crates/rstest-bdd/tests/runner_sequence_props.rs` asserts over generated
/// plans.
///
/// # Not `Send`
///
/// The returned future is **not** `Send`, because step scope guards are thread
/// bound. A caller cannot `tokio::spawn` it and must use a current-thread or
/// thread-per-scenario runtime. This is inherited from the step execution path
/// rather than chosen here, and it is why the guidance is a runtime *shape*
/// rather than "any runtime".
///
/// # Cancellation
///
/// Dropping the future cancels the run: no outcome is produced, and the
/// in-flight step's own future is dropped where it stood. Synchronous scope
/// cleanup still happens, because the future owns the scope — it is taken by
/// value, so dropping the future drops the scope and runs the cleanup guard.
/// That guard is what clears any step-returned fixture overrides, so a
/// cancelled run does not leave the context half-written; the evidence is
/// `tests/runner_cancel.rs`, which asserts both the drop and the cleanup.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{
///     StepContext,
///     StepKeyword,
///     runner::{ScenarioPlanBuilder, ScenarioScope, ScenarioStatus, run_scenario_async},
/// };
///
/// let mut ctx = StepContext::default();
/// let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
///     .step_at(StepKeyword::Given, "an undefined step", 3)
///     .build();
///
/// let runtime = tokio::runtime::Builder::new_current_thread()
///     .build()
///     .expect("a current-thread runtime builds");
/// let outcome = runtime.block_on(run_scenario_async(&plan, ScenarioScope::new(&mut ctx)));
///
/// // No step definition is registered in this doctest, so the run stops at the
/// // first invocation rather than unwinding.
/// assert_eq!(outcome.status(), ScenarioStatus::Failed);
/// ```
pub async fn run_scenario_async<H>(
    plan: &ScenarioPlan,
    mut scope: ScenarioScope<'_, '_, H>,
) -> ScenarioOutcome {
    run_scenario_in_scope_async(plan, &mut scope).await
}

/// Drive `plan` asynchronously with a scope the caller keeps alive.
///
/// The asynchronous counterpart of [`run_scenario_in_scope`]. The future
/// borrows the scope; dropping the future does not drop the scope, so the
/// caller that owns the scope decides when cleanup runs. A generated async
/// scenario owns the scope for its whole body, so cancellation drops the scope
/// and its cleanup guard together with the scenario future.
pub(crate) async fn run_scenario_in_scope_async<H>(
    plan: &ScenarioPlan,
    scope: &mut ScenarioScope<'_, '_, H>,
) -> ScenarioOutcome {
    let (fail_on_skipped, ctx) = scope.split();
    engine::drive_async::drive(plan, ctx, fail_on_skipped).await
}

/// Record a scenario whose precondition rejected it before any step ran.
///
/// The generated `skip_unless` bridge calls this narrow entry point: the
/// predicate has already been evaluated and the plan, scope, and resolved
/// skip policy are in hand, but no step was executed. The result is the same
/// [`ScenarioOutcome`] shape a driver produces: `Skipped` with a
/// precondition-origin [`ScenarioSkip`] and every
/// planned invocation recorded as bypassed. The skip policy is resolved here
/// exactly as both drivers resolve it, so a forced precondition skip folds to
/// [`FailureSite::ForcedPreconditionSkip`](crate::runner::FailureSite).
///
/// # Examples
///
/// ```
/// use rstest_bdd::{
///     StepContext,
///     StepKeyword,
///     runner::{ScenarioPlanBuilder, ScenarioScope, ScenarioStatus, precondition_skip},
/// };
///
/// let mut ctx = StepContext::default();
/// let plan = ScenarioPlanBuilder::new("demo", "spec/cases.toml")
///     .step_at(StepKeyword::Given, "a step", 5)
///     .build();
/// let scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
/// let outcome = precondition_skip(&plan, scope, Some("gate closed".to_owned()));
/// assert_eq!(outcome.status(), ScenarioStatus::Skipped);
/// assert!(outcome.skip().is_some_and(|skip| skip.is_precondition()));
/// ```
pub fn precondition_skip<H>(
    plan: &ScenarioPlan,
    mut scope: ScenarioScope<'_, '_, H>,
    rejection: Option<String>,
) -> ScenarioOutcome {
    engine::precondition_skip(plan, &mut scope, rejection)
}
