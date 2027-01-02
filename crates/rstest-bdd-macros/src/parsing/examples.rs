//! Extraction of example tables from scenarios.
//!
//! An Examples table is flattened across every block of one outline. Cells,
//! merged tags, the row's descriptive rstest case label, and the scenario
//! title rendered for that row stay together in an [`OutlineRow`] so tag
//! filtering cannot separate a row from its name. All-empty rows remain
//! excluded from case generation and consume no label.

use proc_macro2::TokenStream;
use rstest_bdd_patterns::find_outline_placeholders;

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
    /// Scenario title with this row's placeholders substituted.
    display_name: String,
}

impl OutlineRow {
    /// Build a row from its cells, merged tags, and allocated case label.
    ///
    /// Callers outside extraction pass `None` only for an all-empty row, which
    /// generates no case. Extraction allocates a label for every retained row.
    pub(crate) fn new(
        cells: Vec<String>,
        tags: Vec<String>,
        case_name: Option<String>,
        display_name: String,
    ) -> Self {
        Self {
            cells,
            tags,
            case_name,
            display_name,
        }
    }

    /// Tags inherited from the feature, scenario, and Examples block.
    pub(crate) fn tags(&self) -> &[String] { &self.tags }

    /// Scenario title rendered against this row's values.
    pub(crate) fn display_name(&self) -> &str { &self.display_name }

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

/// Render one Examples row as diagnostic `header = "value"` pairs.
///
/// Pairs follow header order. Headers keep their written spelling with control
/// characters escaped, and values are quoted and escaped with Rust's string
/// debug formatting, so embedded quotes, backslashes, and control characters in
/// either column cannot break the single-line failure context.
pub(crate) fn format_example_pairs(headers: &[String], cells: &[String]) -> String {
    // Ordinary header text stays verbatim, including quotes and backslashes,
    // while control characters become escape sequences so a decoded Gherkin
    // cell such as `note\nkind` cannot split the diagnostic line.
    let escape_header_controls = |header: &str| -> String {
        let mut escaped = String::with_capacity(header.len());
        for character in header.chars() {
            if character.is_control() {
                escaped.extend(character.escape_default());
            } else {
                escaped.push(character);
            }
        }
        escaped
    };
    headers
        .iter()
        .zip(cells)
        .map(|(header, value)| format!("{} = {value:?}", escape_header_controls(header)))
        .collect::<Vec<_>>()
        .join(", ")
}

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

    /// Iterate the case-generating rows with their cells, tags, and rendered
    /// display name.
    ///
    /// The display name is the row's title rendered against its own values.
    /// Every per-row runtime value — tags, step array, case index, and title —
    /// comes from this one sequence, so the hidden case index cannot pick one
    /// row's title and another row's steps.
    pub(crate) fn cases_with_names(
        &self,
    ) -> impl Iterator<Item = (&[String], &[String], &str)> + '_ {
        self.rows.iter().filter_map(|row| {
            row.as_case()
                .map(|(_, cells)| (cells, row.tags(), row.display_name()))
        })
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

/// Render the declaration title for one Examples row.
///
/// Matches come from the original title only and each cell value is copied
/// once, so a value that itself looks like a placeholder stays verbatim. An
/// undeclared angle-bracket token is literal text, exactly as it is in step
/// content; a declared header that the row does not supply is a parse defect
/// the width validation has already rejected.
fn render_display_name(scenario_name: &str, headers: &[String], row: &[String]) -> String {
    let references = find_outline_placeholders(scenario_name, headers);
    if references.is_empty() {
        return scenario_name.to_owned();
    }

    let mut rendered = String::with_capacity(scenario_name.len());
    let mut cursor = 0;
    for reference in references {
        if let Some(fragment) = scenario_name.get(cursor..reference.range.start) {
            rendered.push_str(fragment);
        }
        if let Some(value) = row.get(reference.header_index) {
            rendered.push_str(value);
        }
        cursor = reference.range.end;
    }
    if let Some(fragment) = scenario_name.get(cursor..) {
        rendered.push_str(fragment);
    }
    rendered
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
        let Some((headers, data_rows)) = table.rows.split_first() else {
            continue;
        };
        let block_name = examples
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        for cells in data_rows {
            validate_row_width(cells, row_number, expected_width)?;
            row_number += 1;
            let display_name = render_display_name(&scenario.name, headers, cells);
            let case_name = if row_has_values(cells) {
                let label = namer.name(block_name, cells).map_err(|error| {
                    error_to_tokens(&syn::Error::new(
                        proc_macro2::Span::call_site(),
                        error.to_string(),
                    ))
                })?;
                Some(label)
            } else {
                None
            };
            rows.push(OutlineRow::new(
                cells.clone(),
                tags.clone(),
                case_name,
                display_name,
            ));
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

#[cfg(test)]
#[path = "examples/example_pairs_properties.rs"]
mod example_pairs_properties;

#[cfg(test)]
#[path = "examples/row_alignment_properties.rs"]
mod row_alignment_properties;

#[cfg(test)]
#[path = "examples/name_allocation_properties.rs"]
mod name_allocation_properties;
