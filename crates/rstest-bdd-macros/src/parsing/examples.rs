//! Extraction of example tables from scenarios.
//!
//! An Examples table is flattened across every block of one outline. Cells,
//! merged tags, and the row's descriptive rstest case label stay together in
//! an [`OutlineRow`] so tag filtering cannot separate a row from its name.
//! All-empty rows remain excluded from case generation and consume no label.

use proc_macro2::TokenStream;

use crate::{
    parsing::case_names::CaseNamer,
    utils::errors::error_to_tokens,
    validation::examples::{
        extract_and_validate_headers,
        validate_header_consistency,
        validate_row_width,
    },
};

/// One data row of a `Scenario Outline` Examples table.
///
/// The label is `Some` exactly when the row generates a case. It is allocated
/// in source order before tag filtering, so a surviving row keeps its suffix
/// even when earlier rows are removed.
#[derive(Clone, Debug)]
pub(crate) struct OutlineRow {
    /// Values from the row's cells, in header order.
    cells: Vec<String>,
    /// Tags inherited from the feature, scenario, and Examples block.
    tags: Vec<String>,
    /// Label emitted as `#[case::<label>(...)]`, or `None` for an empty row.
    case_name: Option<String>,
}

impl OutlineRow {
    /// Build a row from its cells, merged tags, and allocated case label.
    ///
    /// Callers outside extraction pass `None` only for an all-empty row, which
    /// generates no case. Extraction allocates a label for every retained row.
    pub(crate) fn new(cells: Vec<String>, tags: Vec<String>, case_name: Option<String>) -> Self {
        Self {
            cells,
            tags,
            case_name,
        }
    }

    /// Tags inherited from the feature, scenario, and Examples block.
    pub(crate) fn tags(&self) -> &[String] { &self.tags }

    /// The case label and cells to emit, when this row generates a case.
    ///
    /// All-empty rows produce no case and therefore no label.
    pub(crate) fn as_case(&self) -> Option<(&str, &[String])> {
        self.case_name
            .as_deref()
            .map(|name| (name, self.cells.as_slice()))
    }
}

/// Rows parsed from a `Scenario Outline` examples table.
#[derive(Clone, Debug)]
pub(crate) struct ExampleTable {
    /// Column headers shared by every Examples block.
    pub(crate) headers: Vec<String>,
    /// Data rows in source order across all blocks.
    pub(crate) rows: Vec<OutlineRow>,
}

/// Returns true when an Examples row carries at least one non-empty cell.
///
/// A fully blank row separates groups visually and generates no test case.
fn row_has_values(row: &[String]) -> bool { row.iter().any(|cell| !cell.is_empty()) }

impl ExampleTable {
    /// Keep only the rows whose tags satisfy `keep`.
    ///
    /// Returns `false` without changing the table when no row matches; this
    /// preserves the existing no-match behaviour callers rely on for tag
    /// diagnostics.
    pub(crate) fn retain_rows_by_tags(&mut self, keep: impl Fn(&[String]) -> bool) -> bool {
        let kept: Vec<bool> = self.rows.iter().map(|row| keep(row.tags())).collect();
        if !kept.contains(&true) {
            return false;
        }
        let mut matched = kept.into_iter();
        self.rows.retain(|_| matched.next().unwrap_or(false));
        true
    }

    /// Iterate the rows that generate test cases, paired with their effective
    /// tags.
    ///
    /// All-empty rows generate no `#[case(...)]` attribute, so they are skipped
    /// here. Every consumer that numbers cases uses this iterator, which keeps
    /// compile-time case attributes, runtime step selection, and per-row
    /// metadata on the same compact index.
    pub(crate) fn cases(&self) -> impl Iterator<Item = (&[String], &[String])> + '_ {
        self.rows
            .iter()
            .filter_map(|row| row.as_case().map(|(_, cells)| (cells, row.tags())))
    }
}

/// Provides the internal `should_process_outline` operation.
fn should_process_outline(scenario: &gherkin::Scenario) -> bool {
    scenario.keyword == "Scenario Outline" || !scenario.examples.is_empty()
}

/// Provides the internal `get_first_examples_table` operation.
fn get_first_examples_table(scenario: &gherkin::Scenario) -> Result<&gherkin::Table, TokenStream> {
    scenario
        .examples
        .first()
        .and_then(|ex| ex.table.as_ref())
        .ok_or_else(|| {
            error_to_tokens(&syn::Error::new(
                proc_macro2::Span::call_site(),
                format!(
                    "Scenario Outline missing Examples table for '{}'",
                    scenario.name
                ),
            ))
        })
}

/// Flatten one outline's Examples blocks into named row records.
///
/// Rows are validated in source order, labels are allocated across all blocks
/// before any filtering, and an all-empty row consumes no name.
fn collect_rows(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
    expected_width: usize,
) -> Result<Vec<OutlineRow>, TokenStream> {
    let mut namer = CaseNamer::default();
    let mut rows = Vec::new();
    let mut row_number = 2usize;
    for examples in &scenario.examples {
        let Some(table) = examples.table.as_ref() else {
            continue;
        };
        let tags = crate::parsing::tags::merge_tag_sets(base_tags, &examples.tags);
        let block_name = examples
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        for cells in table.rows.iter().skip(1) {
            validate_row_width(cells, row_number, expected_width)?;
            row_number += 1;
            let case_name = row_has_values(cells).then(|| namer.name(block_name, cells));
            rows.push(OutlineRow::new(cells.clone(), tags.clone(), case_name));
        }
    }
    Ok(rows)
}

/// Extract examples table data from a scenario if present.
pub(crate) fn extract_examples(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
) -> Result<Option<ExampleTable>, TokenStream> {
    if !should_process_outline(scenario) {
        return Ok(None);
    }

    let first_table = get_first_examples_table(scenario)?;
    let headers = extract_and_validate_headers(first_table)?;
    validate_header_consistency(scenario, &headers)?;
    let rows = collect_rows(scenario, base_tags, headers.len())?;

    Ok(Some(ExampleTable { headers, rows }))
}

#[cfg(test)]
#[path = "examples/tests.rs"]
mod tests;
