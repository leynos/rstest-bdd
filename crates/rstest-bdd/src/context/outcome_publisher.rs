//! Publication seam that converts a runner outcome once and records it.
//!
//! The generated scenario body, the precondition bridge, and the harness
//! adapter all hand a finished [`ScenarioOutcome`] to this seam. It converts
//! the outcome with the one production conversion and pushes the record to the
//! process-global collector (`crate::reporting::record`). A conversion error
//! panics without publishing, so an inconsistent record never reaches a
//! reporter.
//!
//! The record holds only source identity, tags, scope, and the canonical
//! failure or skip facts; it carries no rendered catalogue text, so nothing in
//! it needs re-resolving against the language active at publication time.
//!
//! The global collector is the deliberate publication boundary: the JSON and
//! `JUnit` reporters and the diagnostics registry dump read a non-clearing
//! snapshot of the process-wide record set through `reporting::snapshot`, and
//! a generated test has no per-run sink to thread through its expansion. Tests
//! isolate by draining the collector with `reporting::drain` under a serial
//! guard rather than by injecting a sink. See `docs/developers-guide.md`.

use crate::{
    context::outcome_presentation::{
        panic_conversion_failure,
        panic_empty_plan,
        panic_forced_skip,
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

/// Fold a published outcome and panic when it must fail the harness.
///
/// An empty plan keeps the empty-plan wording; a forced skip panics with the
/// `fail_on_skipped` diagnostic.
fn reject_forced_skip(plan: &ScenarioPlan, outcome: ScenarioOutcome) {
    if let Err(failure) = outcome.into_harness_result() {
        panic_forced_skip(plan, &failure);
    }
}

/// Record a rejected `skip_unless` precondition.
///
/// The caller supplies the `fail_on_skipped` value resolved once at run start,
/// so this path reads no process-global configuration and needs no
/// [`ScenarioScope`](crate::runner::ScenarioScope). Bypassed-step diagnostics
/// are recorded by the generated prelude before this call (through
/// `__macro_support::record_precondition_bypassed`), so this command is only
/// the runner assembly and the publication: assemble the outcome, hand it to
/// [`publish_skip`], which converts and publishes the record once and rejects
/// a folded failure. An empty plan is reported as the empty-plan failure it
/// is, not as a skip forced by `fail_on_skipped`; only a forced skip produces
/// the `fail_on_skipped` message.
///
/// # Panics
///
/// Panics without publishing when the outcome does not convert, after
/// publishing when the plan is empty, and after publishing when
/// `fail_on_skipped` turns the skip into a forced failure.
pub fn finish_precondition(plan: &ScenarioPlan, fail_on_skipped: bool, message: Option<String>) {
    let outcome = crate::runner::precondition_skip_outcome(plan, fail_on_skipped, message);
    publish_skip(plan, outcome);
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
    reject_forced_skip(plan, outcome);
}
