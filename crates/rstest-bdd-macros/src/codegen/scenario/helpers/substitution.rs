//! Outline placeholder substitution for step text, `DocString`s, and tables.
//!
//! A declared Examples header turns an exact `<name>` token into a reference;
//! every other angle-bracket sequence stays literal. Substitution copies each
//! row value once and never rescans inserted text, so a value that itself
//! looks like a reference stays verbatim.

use rstest_bdd_patterns::find_outline_placeholders;

use super::steps::{
    ProcessedStepTokens,
    SubstitutedDocString,
    SubstitutionContext,
    process_steps_with_context,
};
use crate::codegen::scenario::domain::{ExampleHeaders, ExampleRow, StepText};

/// Result type for substituted step content: (text, docstring, table).
type SubstitutedStepContent = (
    String,
    Option<SubstitutedDocString>,
    Option<Vec<Vec<String>>>,
);

/// Substitutes declared Examples references in one text value.
///
/// Matches come from the original text only, and each row value is copied
/// once, so a value that itself looks like a reference stays verbatim.
fn substitute_text(text: &str, context: &SubstitutionContext<'_>) -> String {
    let references = find_outline_placeholders(text, context.headers.as_slice());
    if references.is_empty() {
        return text.to_owned();
    }

    let mut rendered = String::with_capacity(text.len());
    let mut cursor = 0;
    for reference in references {
        push_source_range(&mut rendered, text, cursor, reference.range.start);
        let Some(value) = context.row.as_slice().get(reference.header_index) else {
            panic!("row length must match headers length; this indicates a parsing bug");
        };
        rendered.push_str(value);
        cursor = reference.range.end;
    }
    push_source_range(&mut rendered, text, cursor, text.len());
    rendered
}

/// Copies `text[start..end]` into `output`.
///
/// The offsets come from the reference matcher over the same text, so they
/// always fall on character boundaries.
fn push_source_range(output: &mut String, text: &str, start: usize, end: usize) {
    let Some(fragment) = text.get(start..end) else {
        unreachable!("outline reference ranges are valid character boundaries");
    };
    output.push_str(fragment);
}

/// Provides the internal `substitute_table_placeholders` operation.
fn substitute_table_placeholders(
    table: &[Vec<String>],
    context: &SubstitutionContext<'_>,
) -> Vec<Vec<String>> {
    table
        .iter()
        .map(|table_row| {
            table_row
                .iter()
                .map(|cell| substitute_text(cell, context))
                .collect()
        })
        .collect()
}

/// Substitutes declared references in step text, docstring, and table cells.
///
/// Returns the substituted text, docstring, and table for a single step given
/// the substitution context containing Examples table headers and row values.
pub(super) fn substitute_step_content(
    text: &StepText,
    docstring: Option<&SubstitutedDocString>,
    table: Option<&[Vec<String>]>,
    context: &SubstitutionContext<'_>,
) -> SubstitutedStepContent {
    let substituted_text = substitute_text(text.as_str(), context);
    let substituted_docstring = docstring.map(|document| SubstitutedDocString {
        content: substitute_text(&document.content, context),
        annotation: document
            .annotation
            .as_deref()
            .map(|annotation| substitute_text(annotation, context)),
        source: document.source,
    });
    let substituted_table = table.map(|t| substitute_table_placeholders(t, context));

    (substituted_text, substituted_docstring, substituted_table)
}

/// Process steps with placeholder substitution for one Examples row.
///
/// Substitutes declared Examples references in step text, docstrings, and
/// table cells with values from the given Examples row, then converts to token
/// streams.
///
/// # Arguments
///
/// * `steps` - The parsed steps from the scenario
/// * `headers` - Column headers from the Examples table
/// * `row` - Values for the current row, aligned with headers
///
/// # Returns
///
/// The processed executor tokens and diagnostic source pairs with all declared
/// references substituted.
pub(crate) fn process_steps_substituted(
    steps: &[crate::parsing::feature::ParsedStep],
    headers: &ExampleHeaders,
    row: &ExampleRow,
) -> ProcessedStepTokens {
    let context = SubstitutionContext::new(headers, row);
    process_steps_with_context(steps, Some(&context))
}
