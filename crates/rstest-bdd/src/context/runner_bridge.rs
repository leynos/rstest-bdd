//! Runtime bridge that lets macro-generated scenarios call the runner.
//!
//! Generated scenario tests still own fixture setup, harness invocation and
//! the user body, but they no longer decide what a run means: the bridge
//! runs the lowered [`ScenarioPlan`] through
//! [`run_scenario`](crate::runner::run_scenario) or
//! [`run_scenario_async`](crate::runner::run_scenario_async), publishes the
//! converted record through the publication seam, and turns the canonical fold
//! failure into the pre-migration test panic.
//!
//! # Separation from the publication seam
//!
//! The plan is built by `macro_plan` and the record is published by
//! [`super::outcome_publisher`](crate::context::__macro_support); this module
//! adds only the runner call and the failure translation a generated test
//! needs: re-rendering a failing step's localized error, appending the
//! failure-context block, and the `fail_on_skipped` panic text. The plan handed
//! to the runner and to the conversion is the same plan, so the conversion's
//! identity checks always agree with the run.
//!
//! # Pass recording
//!
//! A generated test that finishes its steps and body without a terminal event
//! records a pass. [`PassRecorder`] owns that decision: it records a pass on
//! drop only when nothing else recorded an outcome and no unwind is in
//! progress, and a body that a harness awaits or that is an `async fn` test
//! records only after [`PassRecorder::complete`] marks the body finished, so a
//! future dropped at a suspension point never produces a pass.
//!
//! # Bypassed-step diagnostics
//!
//! The generated skip handling of the pre-migration tests recorded bypassed
//! steps for a skipped scenario; the runner does not own that diagnostic
//! registry. The bridge records them here through
//! [`crate::record_bypassed_steps`] for a runner skip, using the same
//! `BypassedScenario` descriptor and scope the old generated handler used.

use std::cell::Cell;

use super::failure_context::{FailureReporting, NO_REPORTING, panic_with_failure};
use crate::{
    StepContext,
    runner::{
        ScenarioOutcome,
        ScenarioPlan,
        ScenarioScope,
        run_scenario_in_scope,
        run_scenario_in_scope_async,
    },
};

/// Publishes the pass record for a scenario that finished without an outcome.
///
/// A generated scenario finishes when its steps and body return normally. The
/// recorder is dropped at the end of the generated test function; if no other
/// path recorded a skip or failure and no unwind is in progress, that drop
/// publishes one `Passed` record. A fallible body that returns `Err` marks the
/// recorder first, and an awaited body only records after [`complete`]. A plan
/// with no steps is never a pass: its drop panic comes from the production
/// conversion, which cannot build a passing record for an empty plan.
///
/// [`complete`]: Self::complete
pub struct PassRecorder {
    /// The plan the pass record is built from.
    plan: ScenarioPlan,
    /// Set once another path has recorded an outcome, suppressing the pass.
    recorded: Cell<bool>,
    /// Whether the pass may only be recorded after [`complete`](Self::complete).
    require_completion: bool,
    /// Set once a harness body reaches its completion boundary.
    completed: Cell<bool>,
}

impl PassRecorder {
    /// Start recording passes for `plan`.
    ///
    /// A blocking test function records on drop; an awaited body records only
    /// after [`complete`](Self::complete), because a caller or harness may
    /// drop the body future at a suspension point.
    #[must_use]
    pub fn new(plan: ScenarioPlan, require_completion: bool) -> Self {
        Self {
            plan,
            recorded: Cell::new(false),
            require_completion,
            completed: Cell::new(false),
        }
    }

    /// Suppress the pass record; another path already recorded an outcome.
    ///
    /// Takes `&self` so a generated body can mark a fallible return without a
    /// mutable binding, which an infallible body would warn on.
    pub fn mark_recorded(&self) { self.recorded.set(true); }

    /// Mark the awaited body finished and return its outcome unchanged.
    pub fn complete<T>(&self, outcome: T) -> T {
        self.completed.set(true);
        outcome
    }
}

impl Drop for PassRecorder {
    fn drop(&mut self) {
        if self.recorded.get() || std::thread::panicking() {
            return;
        }
        if self.require_completion && !self.completed.get() {
            return;
        }
        let outcome = passed_outcome(&self.plan);
        match super::outcome_publisher::publish_outcome_and_fold(&self.plan, &outcome) {
            Ok(()) => {}
            Err(failure) => panic_with_failure(&self.plan, &failure, &NO_REPORTING),
        }
    }
}

/// Assemble the passing outcome for a scenario that finished its steps.
///
/// Every planned invocation is recorded as passed. The runner drivers build
/// the same outcome from their own step records; the recorder only needs the
/// outcome the pass record converts from, so this mirrors the driver's
/// assembly without re-running any step.
fn passed_outcome(plan: &ScenarioPlan) -> ScenarioOutcome {
    let steps = plan
        .steps()
        .iter()
        .enumerate()
        .map(|(index, invocation)| crate::runner::StepOutcome::passed(index, invocation, None))
        .collect();
    crate::runner::assemble(
        steps,
        None,
        crate::runner::SkipPolicy::for_plan(plan),
        crate::runner::scenario_identity(plan),
    )
}

/// Wrap a generated scenario's context in the scope its test owns.
///
/// The generated test keeps the scope alive across its fixture postlude and
/// user body, then drops it at function exit. Unlike [`ScenarioScope::new`],
/// which catches and logs cleanup destructor panics for the public runner
/// contract, this scope logs each panic and then resumes the first one after
/// draining every override, provided no unwind is already in progress. That
/// restores the pre-migration generated-test behaviour: a passing scenario
/// whose retained override has a panicking destructor fails its test.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{__macro_support::generated_scenario_scope, StepContext};
///
/// let mut ctx = StepContext::default();
/// let scope = generated_scenario_scope(&mut ctx);
/// drop(scope);
/// ```
#[must_use]
pub fn generated_scenario_scope<'ctx, 'fix>(
    ctx: &'ctx mut StepContext<'fix>,
) -> ScenarioScope<'ctx, 'fix> {
    ScenarioScope::for_generated_test(ctx)
}

/// Execute `plan` synchronously, publish its record and translate failure.
///
/// The panic text matches the pre-migration generated test: a step failure
/// re-renders the localized `ExecutionError` with the failure-context block
/// appended, a forced skip names the skipping step's line, and any other fold
/// failure (a forced precondition skip, or an empty plan) panics with the
/// runner's own message.
///
/// The generated test creates the [`ScenarioScope`] and keeps it alive until
/// after its user body, so cleanup runs at the same point it did before the
/// macro cutover. This function only borrows the scope; it never drops it.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{
///     __macro_support::{FailureReporting, MacroPlanSpec, macro_plan, run_plan_sync},
///     StepContext,
///     StepKeyword,
///     StepScope,
///     localization::strip_directional_isolates,
/// };
///
/// let tags: rstest_bdd::reporting::ScenarioTags = Vec::new().into();
/// let plan = macro_plan(MacroPlanSpec {
///     scenario_name: "demo",
///     feature_path: "tests/demo.feature",
///     scenario_line: 1,
///     scope: StepScope::global(),
///     tags: &tags,
///     allow_skipped: false,
///     steps: &[(StepKeyword::Given, "an undefined step", None, None, Some(2))],
/// });
/// let mut ctx = StepContext::default();
/// let mut scope = rstest_bdd::runner::ScenarioScope::new(&mut ctx);
/// let reporting = FailureReporting {
///     rule_name: None,
///     example_pairs: None,
///     step_sources: &[("Given", "an undefined step")],
/// };
/// let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
///     run_plan_sync(&plan, &mut scope, &reporting);
/// }))
/// .expect_err("an undefined step must fail the scenario");
/// let message = panic.downcast_ref::<String>().map_or_else(
///     || {
///         panic
///             .downcast_ref::<&str>()
///             .copied()
///             .unwrap_or("")
///             .to_owned()
///     },
///     Clone::clone,
/// );
/// let message = strip_directional_isolates(&message);
/// assert!(message.starts_with(
///     "Step not found at index 0: Given an undefined step \
///      (feature: tests/demo.feature, scenario: demo)"
/// ));
/// assert!(message.contains("\n  at tests/demo.feature:2"));
/// ```
pub fn run_plan_sync(
    plan: &ScenarioPlan,
    scope: &mut ScenarioScope<'_, '_>,
    failure: &FailureReporting<'_>,
) -> bool {
    let outcome = run_scenario_in_scope(plan, scope);
    finish(plan, outcome, failure)
}

/// Execute `plan` asynchronously, publish its record and translate failure.
///
/// The asynchronous counterpart of [`run_plan_sync`]. The generated scenario
/// owns the scope across its body, so dropping a cancelled scenario future
/// drops the scope and runs the cleanup guard. This function only borrows the
/// scope.
pub async fn run_plan_async(
    plan: &ScenarioPlan,
    scope: &mut ScenarioScope<'_, '_>,
    failure: &FailureReporting<'_>,
) -> bool {
    let outcome = run_scenario_in_scope_async(plan, scope).await;
    finish(plan, outcome, failure)
}

/// Execute `plan` under a harness-selected run mode.
///
/// A harness that drives the body synchronously ([`ScenarioRunMode::Blocking`])
/// runs the synchronous driver without ever awaiting, and one that awaits the
/// body (`Awaited`) runs the asynchronous driver and genuinely suspends on
/// native `async fn` steps, matching
/// [`run_scenario`](crate::runner::run_scenario)'s and
/// [`run_scenario_async`](crate::runner::run_scenario_async)'s own split.
pub async fn run_plan_harness(
    plan: &ScenarioPlan,
    scope: &mut ScenarioScope<'_, '_>,
    mode: ScenarioRunMode,
    failure: &FailureReporting<'_>,
) -> bool {
    match mode {
        ScenarioRunMode::Blocking => run_plan_sync(plan, scope, failure),
        ScenarioRunMode::Awaited => run_plan_async(plan, scope, failure).await,
    }
}

/// How the enclosing harness drives the scenario body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioRunMode {
    /// The harness drives the body without suspending.
    Blocking,
    /// The harness awaits the body to completion.
    Awaited,
}

impl ScenarioRunMode {
    /// Select the run mode from a harness's `RunMode::is_async()` flag.
    #[must_use]
    pub const fn from_is_async(is_async: bool) -> Self {
        if is_async {
            Self::Awaited
        } else {
            Self::Blocking
        }
    }
}

/// Record a rejected `skip_unless` precondition, its bypassed steps and its
/// record, then return or panic according to the resolved skip policy.
///
/// The generated precondition branch runs this before fixtures or any harness
/// are constructed. A rejection is handed to the runner's narrow precondition
/// bridge, converted through the production conversion and published once; a
/// policy-forced rejection panics with the pre-migration message. An empty
/// plan is reported as the empty-plan failure it is, with its feature and
/// scenario named, not as a skip forced by `fail_on_skipped`.
///
/// # Panics
///
/// Panics without publishing when the outcome does not convert, after
/// publishing when the plan is empty, and after publishing when
/// `fail_on_skipped` turns the skip into a forced failure.
pub fn finish_precondition(plan: &ScenarioPlan, message: Option<String>) {
    let mut context = StepContext::default();
    let scope = ScenarioScope::new(&mut context);
    let outcome = crate::runner::precondition_skip(plan, scope, message);
    record_bypassed(plan, &outcome);
    match super::outcome_publisher::publish_outcome_and_fold(plan, &outcome) {
        Ok(()) => {}
        Err(failure) => {
            if matches!(failure.site(), crate::runner::FailureSite::EmptyPlan) {
                panic!(
                    "Scenario failed: the plan contained no steps\n(feature: {}, scenario: {})",
                    plan.source(),
                    plan.name(),
                );
            }
            panic_with_failure(plan, &failure, &NO_REPORTING);
        }
    }
}

/// Record the outcome and tell the caller whether the user body may run.
///
/// A passing run's record is published by the [`PassRecorder`] once the test
/// body finishes, so this publishes a record only for a skip or a failure. A
/// skip's record is published and the caller returns without running the
/// postlude or the body; a failure never returns because the fold panics.
fn finish(plan: &ScenarioPlan, outcome: ScenarioOutcome, reporting: &FailureReporting<'_>) -> bool {
    record_bypassed(plan, &outcome);
    match outcome.status() {
        crate::runner::ScenarioStatus::Passed => true,
        crate::runner::ScenarioStatus::Skipped => {
            super::outcome_publisher::publish_outcome(plan, &outcome);
            // A permitted skip returns to the caller; a forced skip panics.
            if let Err(failure) = outcome.into_harness_result() {
                panic_with_failure(plan, &failure, reporting);
            }
            false
        }
        _ => match super::outcome_publisher::publish_outcome_and_fold(plan, &outcome) {
            Ok(()) => false,
            Err(failure) => panic_with_failure(plan, &failure, reporting),
        },
    }
}

/// Record every step after the skip point as bypassed for diagnostics.
///
/// A scenario that skipped at step `t` bypasses `t + 1..`, and a precondition
/// skip bypasses every planned step. Nothing is recorded for a pass or a step
/// failure, matching the pre-migration generated skip handler.
fn record_bypassed(plan: &ScenarioPlan, outcome: &ScenarioOutcome) {
    if !crate::diagnostics_enabled() {
        return;
    }
    let Some(skip) = outcome.skip() else {
        return;
    };
    let first = skip.skip_index().map_or(0, |index| index.saturating_add(1));
    let steps = plan
        .steps()
        .iter()
        .skip(first)
        .map(|invocation| (invocation.keyword(), invocation.text()));
    let tags: Vec<String> = plan.tags().map(str::to_owned).collect();
    let scenario_line = plan.source_line().unwrap_or(0);
    crate::record_bypassed_steps(
        crate::BypassedScenario::new(plan.source(), plan.name(), scenario_line)
            .with_tags(&tags)
            .with_reason(skip.message())
            .with_scope(plan.scope()),
        steps,
    );
}
