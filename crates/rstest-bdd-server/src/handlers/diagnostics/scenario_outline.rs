//! Scenario outline example column diagnostics.
//!
//! A Scenario Outline substitutes only `<name>` tokens whose interior exactly
//! matches a declared Examples header (ADR-0038). Every other angle-bracket
//! sequence is literal text, so this module reports only surplus columns:
//! declared headers that no step content references. Undeclared text produces
//! no diagnostic.

use rstest_bdd_patterns::find_outline_placeholders;

use super::{CODE_EXAMPLE_COLUMN_SURPLUS, DIAGNOSTIC_SOURCE};
use crate::{
    handlers::util::span_to_lsp_range,
    indexing::{
        FeatureFileIndex,
        IndexedExampleColumn,
        IndexedExamplesTable,
        IndexedScenarioOutline,
        IndexedStep,
    },
    lsp::{Diagnostic, DiagnosticSeverity},
};

/// Compute diagnostics for surplus scenario outline example columns.
///
/// For each scenario outline, checks every Examples table for column headers
/// that no step content references. A reference is a `<name>` token whose
/// interior exactly matches a header; undeclared angle-bracket text is literal.
///
/// # Example
///
/// ```no_run
/// use rstest_bdd_server::indexing::FeatureFileIndex;
///
/// // Obtain a FeatureFileIndex from indexing
/// # let feature_index: FeatureFileIndex = todo!();
///
/// let diagnostics =
///     rstest_bdd_server::handlers::compute_scenario_outline_column_diagnostics(&feature_index);
/// // Returns a warning for each Examples column no step references.
/// for diag in &diagnostics {
///     println!("{}", diag.message);
/// }
/// ```
#[must_use]
pub fn compute_scenario_outline_column_diagnostics(
    feature_index: &FeatureFileIndex,
) -> Vec<Diagnostic> {
    feature_index
        .scenario_outlines
        .iter()
        .flat_map(|outline| check_outline_columns(feature_index, outline))
        .collect()
}

/// Check every Examples table in one scenario outline.
fn check_outline_columns(
    feature_index: &FeatureFileIndex,
    outline: &IndexedScenarioOutline,
) -> Vec<Diagnostic> {
    outline
        .examples
        .iter()
        .flat_map(|examples| check_examples_table(feature_index, outline, examples))
        .collect()
}

/// Check one Examples table for surplus columns.
fn check_examples_table(
    feature_index: &FeatureFileIndex,
    outline: &IndexedScenarioOutline,
    examples: &IndexedExamplesTable,
) -> Vec<Diagnostic> {
    let headers: Vec<&str> = examples
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    let referenced = referenced_headers(feature_index, outline, &headers);

    examples
        .columns
        .iter()
        .enumerate()
        .filter(|(index, _)| !referenced.get(*index).is_some_and(|found| *found))
        .map(|(_, column)| build_surplus_column_diagnostic(feature_index, column))
        .collect()
}

/// Mark the headers referenced by the outline's background and own steps.
fn referenced_headers(
    feature_index: &FeatureFileIndex,
    outline: &IndexedScenarioOutline,
    headers: &[&str],
) -> Vec<bool> {
    let mut referenced = vec![false; headers.len()];
    let step_indices = outline
        .background_step_indices
        .iter()
        .chain(outline.step_indices.iter());

    for &step_index in step_indices {
        let Some(step) = feature_index.steps.get(step_index) else {
            continue;
        };
        mark_step_references(step, headers, &mut referenced);
    }

    referenced
}

/// Mark every header name referenced by one step's content.
fn mark_step_references(step: &IndexedStep, headers: &[&str], referenced: &mut [bool]) {
    for text in step_texts(step) {
        for placeholder in find_outline_placeholders(text, headers) {
            if let Some(name) = headers.get(placeholder.header_index) {
                mark_matching_headers(name, headers, referenced);
            }
        }
    }
}

/// Mark every header whose name equals `name` as referenced.
///
/// A header name can repeat across Examples blocks, so every equal entry is
/// marked; `referenced` and `headers` are index-aligned.
fn mark_matching_headers(name: &str, headers: &[&str], referenced: &mut [bool]) {
    for (index, header) in headers.iter().enumerate() {
        if *header == name
            && let Some(slot) = referenced.get_mut(index)
        {
            *slot = true;
        }
    }
}

/// Iterate the text-bearing content of a step.
fn step_texts(step: &IndexedStep) -> impl Iterator<Item = &str> + '_ {
    std::iter::once(step.text.as_str())
        .chain(
            step.docstring
                .as_ref()
                .map(|docstring| docstring.value.as_str()),
        )
        .chain(
            step.table
                .iter()
                .flat_map(|table| table.rows.iter().flatten().map(String::as_str)),
        )
}

/// Build a diagnostic for a surplus column.
///
/// Reports on the column header in the Examples table.
fn build_surplus_column_diagnostic(
    feature_index: &FeatureFileIndex,
    column: &IndexedExampleColumn,
) -> Diagnostic {
    let range = span_to_lsp_range(feature_index.line_index(), column.span);

    Diagnostic {
        range,
        severity: Some(DiagnosticSeverity::WARNING),
        code: Some(crate::lsp::NumberOrString::String(
            CODE_EXAMPLE_COLUMN_SURPLUS.to_owned(),
        )),
        code_description: None,
        source: Some(DIAGNOSTIC_SOURCE.to_owned()),
        message: format!(
            concat!(
                "Examples column '{}' is not referenced by any step placeholder in the scenario ",
                "outline",
            ),
            column.name
        ),
        related_information: None,
        tags: None,
        data: None,
    }
}
