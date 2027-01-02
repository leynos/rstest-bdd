//! Panic diagnostics for scenario outcomes that must fail their test.
//!
//! Kept apart from the publication seam so the wording of a harness failure
//! has one home: the precondition bridge, the generated pass-completion
//! boundary and the generated skip handler all render the empty-plan and
//! forced-skip messages through these helpers rather than duplicating the
//! text in generated code.

use crate::{
    reporting::conversion::ConversionError,
    runner::{FailureSite, ScenarioFailure, ScenarioPlan, ScenarioSkip},
};

/// Panic with the conversion error that refused to publish an outcome.
pub(crate) fn panic_conversion_failure(plan: &ScenarioPlan, error: &ConversionError) -> ! {
    panic!("could not record the outcome for {}: {error}", plan.name());
}

/// Panic with the empty-plan diagnostic naming the plan's document and
/// scenario.
///
/// The one wording for an empty plan, shared by the precondition bridge and
/// the report guard's completion boundary so both entry points fail a test
/// with the same message.
pub(crate) fn panic_empty_plan(plan: &ScenarioPlan) -> ! {
    panic!(
        "Scenario failed: the plan contained no steps\n(feature: {}, scenario: {})",
        plan.source(),
        plan.name(),
    );
}

/// Panic with the forced-skip diagnostic for a folded failure.
///
/// An empty plan keeps the empty-plan wording; every other folded failure on
/// a skip path is a skip made fatal by `fail_on_skipped`, naming the skip's
/// reason, the scenario, and the terminal step source when known.
pub(crate) fn panic_forced_skip(plan: &ScenarioPlan, failure: &ScenarioFailure) -> ! {
    if matches!(failure.site(), FailureSite::EmptyPlan) {
        panic_empty_plan(plan);
    }
    let skip_message = failure
        .skip()
        .and_then(ScenarioSkip::message)
        .unwrap_or("scenario skipped")
        .to_owned();
    let suffix = failure.step_source().map_or_else(String::new, |source| {
        format!("\n  at {}:{}", source.path(), source.line())
    });
    panic!(
        "Scenario skipped with fail_on_skipped enabled: {}\n(feature: {}, scenario: {}){}",
        skip_message,
        plan.source(),
        plan.name(),
        suffix,
    );
}
