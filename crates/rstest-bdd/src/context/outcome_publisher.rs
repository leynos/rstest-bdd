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

/// One generated step's compile-time metadata for [`macro_plan`].
///
/// The generated code passes its step table as a slice of these tuples: the
/// step keyword, the step text, an optional docstring, an optional data table,
/// and the step's optional source line.
pub type MacroStepMetadata<'a> = (
    crate::StepKeyword,
    &'a str,
    Option<&'a str>,
    Option<&'a [&'a [&'a str]]>,
    Option<u32>,
);

/// Everything a generated test knows at compile time about its plan.
///
/// One named-field struct rather than a positional list: the document
/// identity, the selected case's tags, the skip permission and the declared
/// steps are all compile-time constants the macro writes into the generated
/// code, and adjacent strings or booleans are easy to transpose. The output
/// is the owned [`ScenarioPlan`] the conversion's identity checks validate
/// against.
#[derive(Debug, Clone, Copy)]
pub struct MacroPlanSpec<'a> {
    /// The scenario's name, as the feature declared it.
    pub scenario_name: &'static str,
    /// The frontend's document path.
    pub feature_path: &'static str,
    /// The scenario's declared line, or `0` when the frontend has none.
    pub scenario_line: u32,
    /// The closed step-library scope.
    pub scope: crate::StepScope,
    /// The selected case's tags.
    pub tags: &'a crate::reporting::ScenarioTags,
    /// Whether the plan itself permits a skip without failing the suite.
    pub allow_skipped: bool,
    /// The scenario's declared steps, in order.
    pub steps: &'a [MacroStepMetadata<'a>],
}

/// Build the scenario plan a generated test records against.
///
/// The generated code hands over its compile-time [`MacroPlanSpec`]; this
/// helper converts the borrowed declarations into an owned [`ScenarioPlan`]
/// so the generated code stays a thin adapter and the conversion's identity
/// checks have one plan to validate against.
#[must_use]
pub fn macro_plan(spec: MacroPlanSpec<'_>) -> ScenarioPlan {
    let MacroPlanSpec {
        scenario_name,
        feature_path,
        scenario_line,
        scope,
        tags,
        allow_skipped,
        steps,
    } = spec;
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
    for step in steps {
        builder = builder.step(step_invocation(feature_path, step));
    }
    builder.build()
}

/// Turn one generated step row into a runner invocation, with its source line
/// attached when the macro recorded one.
fn step_invocation(
    feature_path: &str,
    &(keyword, text, docstring, table, source_line): &MacroStepMetadata<'_>,
) -> crate::runner::StepInvocation {
    let mut invocation = crate::runner::StepInvocation::new(keyword, text.to_owned());
    if let Some(docstring) = docstring {
        invocation = invocation.with_docstring(docstring.to_owned());
    }
    if let Some(rows) = table {
        invocation = invocation.with_table(cells_to_cows(rows));
    }
    if let Some(line) = source_line {
        invocation = invocation.at(crate::runner::SourceLocation::new(
            feature_path.to_owned(),
            line,
            None,
        ));
    }
    invocation
}

/// Convert a table's borrowed cells into the owned rows the invocation stores.
fn cells_to_cows(rows: &[&[&str]]) -> Vec<Vec<std::borrow::Cow<'static, str>>> {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| std::borrow::Cow::Owned((*cell).to_owned()))
                .collect::<Vec<std::borrow::Cow<'static, str>>>()
        })
        .collect()
}
