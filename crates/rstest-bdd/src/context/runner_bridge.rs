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
//! # Bypassed-step diagnostics
//!
//! The pre-migration generated skip handler recorded bypassed steps for a
//! skipped scenario; the runner does not own that diagnostic registry. The
//! bridge records them here through [`crate::record_bypassed_steps`] for a
//! skip or a precondition skip, using the same `BypassedScenario` descriptor
//! and scope the old generated handler used.

use crate::{
    StepContext,
    localization::{message_with_loader, render_or_fallback},
    runner::{
        FailureSite,
        ScenarioFailure,
        ScenarioOutcome,
        ScenarioPlan,
        ScenarioScope,
        ScenarioSkip,
        SourceLocation,
        run_scenario,
        run_scenario_async,
    },
};

/// Inputs the failure-context renderer needs for one scenario.
#[derive(Debug, Clone, Copy)]
pub struct FailureReporting<'a> {
    /// Name of the owning `Rule:`, when the scenario is rule-owned.
    pub rule_name: Option<&'a str>,
    /// Rendered `header = "value"` pairs for the selected outline case.
    pub example_pairs: Option<&'a str>,
    /// Authored `(keyword, text)` pair for every planned step.
    pub step_sources: &'a [(&'a str, &'a str)],
}

/// Execute `plan` synchronously, publish its record and translate failure.
///
/// The panic text matches the pre-migration generated test: a step failure
/// re-renders the localized `ExecutionError` with the failure-context block
/// appended, a forced skip names the skipping step's line, and any other fold
/// failure (a forced precondition skip, or an empty plan) panics with the
/// runner's own message.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{
///     __macro_support::{FailureReporting, macro_plan, run_plan_sync},
///     StepContext,
///     StepKeyword,
///     StepScope,
/// };
///
/// let tags: rstest_bdd::reporting::ScenarioTags = Vec::new().into();
/// let plan = macro_plan(
///     "demo",
///     "tests/demo.feature",
///     1,
///     StepScope::global(),
///     &tags,
///     false,
///     &[(StepKeyword::Given, "an undefined step", None, None)],
///     &[Some(2)],
/// );
/// let mut ctx = StepContext::default();
/// let reporting = FailureReporting {
///     rule_name: None,
///     example_pairs: None,
///     step_sources: &[("Given", "an undefined step")],
/// };
/// let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
///     run_plan_sync(&plan, &mut ctx, &reporting);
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
/// assert!(message.starts_with("Step failed at index 0: Given an undefined step"));
/// assert!(message.contains("\n  at tests/demo.feature:2"));
/// ```
pub fn run_plan_sync(
    plan: &ScenarioPlan,
    ctx: &mut StepContext<'_>,
    failure: &FailureReporting<'_>,
) {
    let outcome = run_scenario(plan, ScenarioScope::new(ctx));
    finish(plan, outcome, failure);
}

/// Execute `plan` asynchronously, publish its record and translate failure.
///
/// The asynchronous counterpart of [`run_plan_sync`]. The scope is taken by
/// value, so dropping a cancelled future still drops the scope and runs the
/// cleanup guard.
pub async fn run_plan_async(
    plan: &ScenarioPlan,
    ctx: &mut StepContext<'_>,
    failure: &FailureReporting<'_>,
) {
    let outcome = run_scenario_async(plan, ScenarioScope::new(ctx)).await;
    finish(plan, outcome, failure);
}

/// Execute `plan` under a harness-selected run mode.
///
/// A harness that drives the body synchronously ([`ScenarioRunMode::Blocking`])
/// runs the synchronous driver without ever awaiting, and one that awaits the
/// body (`Awaited`) runs the asynchronous driver and genuinely suspends on
/// native `async fn` steps, matching [`run_scenario`]'s and
/// [`run_scenario_async`]'s own split.
pub async fn run_plan_harness(
    plan: &ScenarioPlan,
    ctx: &mut StepContext<'_>,
    mode: ScenarioRunMode,
    failure: &FailureReporting<'_>,
) {
    match mode {
        ScenarioRunMode::Blocking => run_plan_sync(plan, ctx, failure),
        ScenarioRunMode::Awaited => run_plan_async(plan, ctx, failure).await,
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

/// Publish the outcome's record, then apply the canonical fold to the test.
fn finish(plan: &ScenarioPlan, outcome: ScenarioOutcome, reporting: &FailureReporting<'_>) {
    record_bypassed(plan, &outcome);
    match super::outcome_publisher::publish_outcome_and_fold(plan, outcome) {
        Ok(()) => {}
        Err(failure) => panic_with_failure(plan, &failure, reporting),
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

/// Panic with the pre-migration failure text or the runner's fold message.
fn panic_with_failure(
    plan: &ScenarioPlan,
    failure: &ScenarioFailure,
    reporting: &FailureReporting<'_>,
) {
    match failure.site() {
        FailureSite::Step(index) => {
            let message = failure_message(plan, failure, index, reporting);
            panic!("{message}");
        }
        FailureSite::ForcedSkip(_) | FailureSite::ForcedPreconditionSkip => {
            let detail = failure
                .skip()
                .and_then(ScenarioSkip::message)
                .unwrap_or("scenario skipped")
                .to_owned();
            let suffix = failure.step_source().map_or_else(String::new, |source| {
                format!("\n  at {}:{}", source.path(), source.line())
            });
            panic!(
                "Scenario skipped with fail_on_skipped enabled: {detail}\n(feature: {}, scenario: {}){suffix}",
                plan.source(),
                plan.name(),
            );
        }
        FailureSite::EmptyPlan => {
            panic!("{}", failure);
        }
    }
}

/// Render a step failure as its localized error plus the context block.
///
/// The generated test's panic never carried the runner's
/// `scenario failed at step {index}: ` prefix, so the rendered error is
/// re-formatted through the shared Fluent catalogue without it. The failure
/// context block names the failing step's own line, the owning rule, the
/// scenario, the outline example, and the authored keyword and executed text.
fn failure_message(
    plan: &ScenarioPlan,
    failure: &ScenarioFailure,
    index: usize,
    reporting: &FailureReporting<'_>,
) -> String {
    let rendered = render_or_fallback(|loader| {
        failure.error().map_or_else(String::new, |error| {
            let path = failure.step_source().map_or_else(
                || plan.source().to_owned(),
                |source| source.path().to_owned(),
            );
            error.format_with_loader_at(loader, Some(&path))
        })
    });
    let context = reporting.context(plan, index);
    format!("{rendered}{context}")
}

impl FailureReporting<'_> {
    /// Build the localized failure-context block for a step failure at `index`.
    ///
    /// Lines are appended only on the failure path, so a passing run never
    /// renders the catalogue block.
    fn context(&self, plan: &ScenarioPlan, index: usize) -> String {
        let mut context = String::new();
        let line = plan
            .steps()
            .get(index)
            .and_then(|invocation| invocation.source().map(SourceLocation::line));
        if let Some(line) = line {
            let location = format!("{}:{line}", plan.source());
            push_line(
                &mut context,
                "failure-context-at",
                &[("location", location)],
            );
        }
        if let Some(rule) = self.rule_name {
            push_line(
                &mut context,
                "failure-context-rule",
                &[("rule", rule.to_owned())],
            );
        }
        push_line(
            &mut context,
            "failure-context-scenario",
            &[("scenario", plan.name().to_owned())],
        );
        if let Some(pairs) = self.example_pairs {
            push_line(
                &mut context,
                "failure-context-example",
                &[("example", pairs.to_owned())],
            );
        }
        let (keyword, step) = self.step_sources.get(index).copied().unwrap_or(("", ""));
        push_line(
            &mut context,
            "failure-context-step",
            &[("keyword", keyword.to_owned()), ("step", step.to_owned())],
        );
        context
    }
}

/// Append one localized line, prefixed by the two-space continuation indent.
fn push_line(context: &mut String, id: &str, args: &[(&str, String)]) {
    let line = render_or_fallback(|loader| {
        message_with_loader(loader, id, |fluent| {
            for (key, value) in args {
                fluent.set((*key).to_owned(), value.clone());
            }
        })
    });
    context.push_str("\n  ");
    context.push_str(&line);
}
