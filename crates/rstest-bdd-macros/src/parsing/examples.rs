//! Extraction of example blocks from scenarios.
//!
//! Gherkin gives every `Examples:` block its own header row. Two blocks may
//! name the same columns in a different order, or declare columns the other
//! block does not have, so this module keeps each block intact rather than
//! lowering them into one shared header vector.
//!
//! The invariants are:
//!
//! - `ExampleTable::blocks` preserves source order, including blocks that declare no table at all.
//! - Every `BlockRow::cells` is aligned with its owning block's `headers`.
//! - A block carries the union of feature, scenario, and block tags, so a row's tags never depend
//!   on another block.
//! - Cells, merged tags, the row's descriptive rstest case label, and the scenario title rendered
//!   for that row stay together in a [`BlockRow`], so tag filtering cannot separate a row from its
//!   name.
//! - All-empty rows remain in the model but generate no case and consume no label.

use proc_macro2::TokenStream;

mod model;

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

pub(crate) use model::{BlockRow, ExampleBlock, ExampleTable};
#[cfg(test)]
pub(crate) use model::{single_block_table, tagged_block_table};

use crate::{
    parsing::{
        case_names::CaseNamer,
        outline_substitution::{RowView, SubstitutionFailure, SubstitutionPlan, TemplateSpec},
    },
    utils::errors::error_to_tokens,
    validation::examples::{RowLocation, validate_row_width},
};

/// Return whether the scenario's `Examples:` blocks should be lowered.
fn should_process_outline(scenario: &gherkin::Scenario) -> bool {
    scenario.keyword == "Scenario Outline" || !scenario.examples.is_empty()
}

/// Build the missing-`Examples:` diagnostic for an outline with no block.
fn missing_examples_error(scenario: &gherkin::Scenario) -> TokenStream {
    error_to_tokens(&syn::Error::new(
        proc_macro2::Span::call_site(),
        format!(
            "Scenario Outline missing Examples table for '{}'",
            scenario.name
        ),
    ))
}

/// Render the declaration title for one Examples row through the shared plan.
///
/// Matches come from the original title only and each cell value is copied
/// once, so a value that itself looks like a placeholder stays verbatim. An
/// undeclared angle-bracket token is literal text, exactly as it is in step
/// content. The plan enforces the row's width before rendering and holds the
/// title's match list across every row of the block.
fn render_display_name(
    plan: &mut SubstitutionPlan<'_>,
    scenario_name: &str,
    row_number: usize,
    cells: &[String],
) -> Result<String, TokenStream> {
    let spec = TemplateSpec::new(scenario_name, "scenario title");
    let slot = plan.register(&spec);
    let row = RowView::new(cells, row_number);
    plan.render(slot, &spec, row)
        .map(std::borrow::Cow::into_owned)
        .map_err(SubstitutionFailure::into_tokens)
}

/// State shared by every `Examples:` block of one outline.
///
/// The label namer and the running row number must survive across blocks, so
/// they travel together through a borrow rather than as separate parameters.
struct OutlineLowering<'a> {
    /// Base tags every block inherits from the feature and scenario.
    base_tags: &'a [String],
    /// Scenario title used to render each row's display name.
    scenario_name: &'a str,
    /// Allocates a stable case label per non-empty row.
    namer: &'a mut CaseNamer,
}

/// Lower one Gherkin `Examples:` block without discarding its identity.
///
/// Each row's width is checked against this block's own header before the row
/// is recorded, so a block whose header differs from its siblings is not
/// compared against a table-wide width. Labels are allocated across blocks in
/// source order so a row keeps its suffix even after filtering.
fn build_block(
    examples: &gherkin::Examples,
    ordinal: usize,
    lowering: &mut OutlineLowering<'_>,
) -> Result<ExampleBlock, TokenStream> {
    let OutlineLowering {
        base_tags,
        scenario_name,
        namer,
    } = lowering;
    let tags = crate::parsing::tags::merge_tag_sets(base_tags, &examples.tags);
    let (headers, rows) = match examples.table.as_ref() {
        Some(table) => {
            let mut source_rows = table.rows.iter();
            let headers = source_rows.next().cloned().unwrap_or_default();
            let mut rows = Vec::new();
            {
                let mut plan =
                    SubstitutionPlan::for_headers(&headers, ordinal, examples.position.line);
                for (row_index, cells) in source_rows.enumerate() {
                    validate_row_width(
                        cells,
                        headers.len(),
                        RowLocation::new(row_index + 2, ordinal, examples.position.line),
                    )?;
                    let display_name =
                        render_display_name(&mut plan, scenario_name, row_index + 2, cells)?;
                    let case_name = cells
                        .iter()
                        .any(|cell| !cell.is_empty())
                        .then(|| namer.name(examples.name.as_deref(), cells));
                    rows.push(BlockRow::new(
                        cells.clone(),
                        case_name,
                        display_name,
                        row_index,
                    ));
                }
            }
            (headers, rows)
        }
        None => (Vec::new(), Vec::new()),
    };

    Ok(ExampleBlock {
        headers,
        rows,
        tags,
        ordinal,
        line: examples.position.line,
        name: examples.name.clone(),
    })
}

/// Extract examples data from a scenario if present.
///
/// Returns `Ok(None)` for a scenario that declares neither the
/// `Scenario Outline` keyword nor an `Examples:` block. A `Scenario Outline`
/// with no `Examples:` declaration is an error, but a declared block that is
/// empty or tableless is valid and simply contributes no cases.
pub(crate) fn extract_examples(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
) -> Result<Option<ExampleTable>, TokenStream> {
    if !should_process_outline(scenario) {
        return Ok(None);
    }

    if scenario.examples.is_empty() {
        return Err(missing_examples_error(scenario));
    }

    let mut namer = CaseNamer::default();
    let mut lowering = OutlineLowering {
        base_tags,
        scenario_name: &scenario.name,
        namer: &mut namer,
    };
    let blocks = scenario
        .examples
        .iter()
        .enumerate()
        .map(|(ordinal, examples)| build_block(examples, ordinal, &mut lowering))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Some(ExampleTable { blocks }))
}

#[cfg(test)]
#[path = "examples/example_pairs_properties.rs"]
mod example_pairs_properties;
#[cfg(test)]
#[path = "examples/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "examples/row_alignment_properties.rs"]
mod row_alignment_properties;
