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
    reporting::conversion::record_from,
    runner::{ScenarioOutcome, ScenarioPlan},
};

/// Convert and publish the record for a finished scenario outcome.
///
/// A conversion error panics without publishing, so an inconsistent pair never
/// reaches a reporter.
///
/// # Panics
///
/// Panics with the conversion error when the plan and outcome do not agree.
pub fn publish_outcome(plan: &ScenarioPlan, outcome: &ScenarioOutcome) {
    let record = match record_from(plan, outcome) {
        Ok(record) => record,
        Err(error) => panic!("could not record the outcome for {}: {error}", plan.name()),
    };
    crate::reporting::record(record);
}

/// Convert and publish a returned runner outcome, then apply the canonical
/// fold to it.
///
/// Returns the outcome's fold failure when the canonical fold rejects it, so
/// the generated body turns exactly that failure into its test panic. The
/// record is published once before either return, so a harness that catches
/// the panic still sees exactly one record. Returns `Ok(())` for a permitted
/// skip, which the fold accepts.
///
/// # Errors
///
/// Returns the outcome's [`ScenarioFailure`](crate::runner::ScenarioFailure)
/// when the canonical fold rejects it. Panics without publishing when the plan
/// and outcome do not convert.
pub fn publish_outcome_and_fold(
    plan: &ScenarioPlan,
    outcome: &ScenarioOutcome,
) -> Result<(), crate::runner::ScenarioFailure> {
    let folded = outcome.clone().into_harness_result();
    publish_outcome(plan, outcome);
    folded
}

/// One lowered step: keyword, text, docstring, and data table.
type MacroStep<'a> = (
    crate::StepKeyword,
    &'a str,
    Option<&'a str>,
    Option<&'a [&'a [&'a str]]>,
);

/// Build the scenario plan a generated test records against.
///
/// The generated code passes compile-time identity, the selected case's tags
/// and skip permission, the closed step scope, the declared steps, and each
/// step's optional source line. This helper converts them into an owned
/// [`ScenarioPlan`] so the generated code stays a thin adapter and the
/// conversion's identity checks have one plan to validate against.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "generated scenario metadata arrives as separate compile-time literals"
)]
pub fn macro_plan(
    scenario_name: &str,
    feature_path: &str,
    scenario_line: u32,
    scope: crate::StepScope,
    tags: &crate::reporting::ScenarioTags,
    allow_skipped: bool,
    steps: &[MacroStep<'_>],
    step_lines: &[Option<u32>],
) -> ScenarioPlan {
    let mut builder =
        crate::runner::ScenarioPlanBuilder::new(scenario_name.to_owned(), feature_path.to_owned())
            .allow_skipped(allow_skipped)
            .scope(scope);
    if scenario_line > 0 {
        builder = builder.at_line(scenario_line);
    }
    for tag in tags.iter() {
        builder = builder.tag(tag.clone());
    }
    for (index, (keyword, text, docstring, table)) in steps.iter().enumerate() {
        let mut invocation = crate::runner::StepInvocation::new(*keyword, (*text).to_owned());
        if let Some(docstring) = docstring {
            invocation = invocation.with_docstring((*docstring).to_owned());
        }
        if let Some(rows) = table {
            invocation = invocation.with_table(
                rows.iter()
                    .map(|row| {
                        row.iter()
                            .map(|cell| std::borrow::Cow::Owned((*cell).to_owned()))
                            .collect::<Vec<std::borrow::Cow<'static, str>>>()
                    })
                    .collect::<Vec<Vec<std::borrow::Cow<'static, str>>>>(),
            );
        }
        if let Some(line) = step_lines.get(index).copied().flatten() {
            invocation = invocation.at(crate::runner::SourceLocation::new(
                feature_path.to_owned(),
                line,
                None,
            ));
        }
        builder = builder.step(invocation);
    }
    builder.build()
}
