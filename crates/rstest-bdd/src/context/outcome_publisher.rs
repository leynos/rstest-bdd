//! Publication seam that converts a runner outcome once and records it.
//!
//! The generated scenario body, the precondition bridge, and the harness
//! adapter all hand a finished [`ScenarioOutcome`] to this seam. It converts
//! the outcome with the one production conversion and pushes the record to the
//! collector. A conversion error panics without publishing, so an inconsistent
//! record never reaches a reporter.
//!
//! The record holds only source identity, tags, scope, and the canonical
//! failure or skip facts; it carries no rendered catalogue text, so nothing in
//! it needs re-resolving against the language active at publication time.

use crate::{
    context::{
        outcome_presentation::{panic_conversion_failure, panic_empty_plan, panic_forced_skip},
        precondition_bypassed::record_precondition_bypassed,
    },
    reporting::conversion::record_from,
    runner::{FailureSite, ScenarioOutcome, ScenarioPlan},
};

/// Convert and publish the record for a finished scenario outcome.
///
/// A conversion error panics without publishing, so an inconsistent pair never
/// reaches a reporter.
///
/// # Panics
///
/// Panics, without publishing a record, when the plan and outcome do not
/// convert through the production conversion.
pub fn publish_outcome(plan: &ScenarioPlan, outcome: &ScenarioOutcome) {
    match record_from(plan, outcome) {
        Ok(record) => crate::reporting::record(record),
        Err(error) => panic_conversion_failure(plan, &error),
    }
}

/// Record a rejected `skip_unless` precondition.
///
/// Hands the rejection to the runner's narrow precondition bridge, converts
/// the outcome through the production conversion, publishes the record once,
/// and panics when the fold rejects the outcome. An empty plan is reported as
/// the empty-plan failure it is, not as a skip forced by `fail_on_skipped`;
/// only a forced skip produces the `fail_on_skipped` message.
///
/// # Panics
///
/// Panics without publishing when the outcome does not convert, after
/// publishing when the plan is empty, and after publishing when
/// `fail_on_skipped` turns the skip into a forced failure.
pub fn finish_precondition(plan: &ScenarioPlan, message: Option<String>) {
    record_precondition_bypassed(plan, message.as_deref());
    let mut context = crate::StepContext::default();
    let scope = crate::runner::ScenarioScope::new(&mut context);
    let outcome = crate::runner::precondition_skip(plan, scope, message);
    publish_outcome(plan, &outcome);
    if let Err(failure) = outcome.into_harness_result() {
        panic_forced_skip(plan, &failure);
    }
}

/// Convert, publish, and reject a scenario whose body ran to completion.
///
/// The report guard calls this when the generated body returns normally with
/// no recorded outcome. The assembled outcome is converted and published
/// once, then folded: a plan with no steps assembles as an
/// [`EmptyPlan`](crate::runner::FailureSite::EmptyPlan) failure, so the record
/// is published as a failure and the harness must fail too. Without the fold
/// an empty scenario would publish a failed record while its test passed.
///
/// # Panics
///
/// Panics without publishing when the plan and outcome do not convert through
/// the production conversion, and after publishing when the plan has no
/// steps.
pub fn publish_completion(plan: &ScenarioPlan, outcome: ScenarioOutcome) {
    publish_outcome(plan, &outcome);
    if let Err(failure) = outcome.into_harness_result()
        && matches!(failure.site(), FailureSite::EmptyPlan)
    {
        panic_empty_plan(plan);
    }
}

/// Convert and publish a generated scenario's skip outcome, then reject it
/// when policy forces the skip to fail.
///
/// The generated skip handler hands over the assembled skip outcome once it
/// has recorded its bypassed steps. An empty plan keeps the empty-plan
/// wording; a forced skip panics with the `fail_on_skipped` diagnostic.
///
/// # Panics
///
/// Panics without publishing when the outcome does not convert, after
/// publishing when the plan is empty, and after publishing when
/// `fail_on_skipped` makes the skip a forced failure.
pub fn publish_skip(plan: &ScenarioPlan, outcome: ScenarioOutcome) {
    publish_outcome(plan, &outcome);
    if let Err(failure) = outcome.into_harness_result() {
        panic_forced_skip(plan, &failure);
    }
}
