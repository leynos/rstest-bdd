//! Bypassed-step diagnostics recorded when a precondition rejects a scenario.
//!
//! A `skip_unless` precondition runs before any step, so every planned
//! invocation is recorded as bypassed in the diagnostics registry with the
//! rejection as its reason. The generated skip prelude calls this through
//! `__macro_support::record_precondition_bypassed` before it publishes the
//! outcome, so the diagnostics write is an explicit generated-code step and
//! the publication seam (`context::outcome_publisher::finish_precondition`)
//! reads no registry state and stays unit-testable without the step registry.

use crate::runner::ScenarioPlan;

/// Record every planned invocation as bypassed for a rejected precondition.
///
/// A precondition skip happens before any step runs, so the diagnostics
/// registry lists every planned step with the rejection as its reason. The
/// generated precondition prelude calls this once it has built the plan and
/// before it publishes the skip record, so the generated path and the
/// diagnostics registry agree on one shape.
#[cfg(feature = "diagnostics")]
pub(super) fn record_precondition_bypassed(plan: &ScenarioPlan, message: Option<&str>) {
    let tags: Vec<String> = plan.tags().map(str::to_owned).collect();
    let scenario_line = plan.source_line().unwrap_or(0);
    let bypassed = plan
        .steps()
        .iter()
        .map(|invocation| (invocation.keyword(), invocation.text()));
    let mut scenario = crate::BypassedScenario::new(plan.source(), plan.name(), scenario_line)
        .with_scope(plan.scope())
        .with_reason(message);
    if !tags.is_empty() {
        scenario = scenario.with_tags(&tags);
    }
    crate::record_bypassed_steps(scenario, bypassed);
}

/// Record every planned invocation as bypassed for a rejected precondition.
///
/// A no-op without the `diagnostics` feature, matching
/// [`record_bypassed_steps`](crate::record_bypassed_steps).
#[cfg(not(feature = "diagnostics"))]
pub(super) fn record_precondition_bypassed(_plan: &ScenarioPlan, _message: Option<&str>) {}
