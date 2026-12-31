//! Bypassed-step diagnostics recorded when a precondition rejects a scenario.
//!
//! A `skip_unless` precondition runs before any step, so every planned
//! invocation is recorded as bypassed in the diagnostics registry with the
//! rejection as its reason. The generated skip handler records the same shape
//! for a step-level skip; this module keeps the precondition route beside the
//! runtime bridge that owns precondition publication.

use crate::runner::ScenarioPlan;

/// Record every planned invocation as bypassed for a rejected precondition.
///
/// A precondition skip happens before any step runs, so the diagnostics
/// registry lists every planned step with the rejection as its reason. The
/// shared skip handler did this in the generator before the conversion moved
/// publication into the runtime; keeping it beside the bridge means a
/// hand-built plan passed to [`finish_precondition`] is covered too.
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
