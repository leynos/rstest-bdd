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
use rstest_bdd_patterns::find_outline_placeholders;

use crate::{
    parsing::case_names::CaseNamer,
    utils::errors::error_to_tokens,
    validation::examples::validate_row_width,
};

/// A single `Examples:` block within a scenario outline.
#[derive(Clone, Debug)]
pub(crate) struct ExampleBlock {
    /// Column headers declared by this block's table.
    ///
    /// Empty when the block declares no table. A tableless block contributes
    /// no cases but remains in the model so source identity is preserved.
    pub(crate) headers: Vec<String>,
    /// Data rows after the header row, each aligned with `headers`.
    pub(crate) rows: Vec<BlockRow>,
    /// Union of feature, scenario, and this block's tags.
    pub(crate) tags: Vec<String>,
    /// Zero-based source position among the scenario's Examples blocks.
    pub(crate) ordinal: usize,
    /// 1-based source line of the `Examples:` keyword.
    pub(crate) line: usize,
    /// Optional name declared after the `Examples:` keyword.
    pub(crate) name: Option<String>,
}

impl ExampleBlock {
    /// Returns a human-readable reference for diagnostics.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// let reference = block.describe();
    /// assert_eq!(reference, "Examples block 2 \"Supplier ordering\" (line 12)");
    /// ```
    pub(crate) fn describe(&self) -> String {
        let name = self
            .name
            .as_ref()
            .map_or_else(String::new, |name| format!(" \"{name}\""));
        format!(
            "Examples block {}{name} (line {})",
            self.ordinal + 1,
            self.line
        )
    }

    /// Iterate this block's rows that generate a test case.
    fn cases(&self) -> impl Iterator<Item = &BlockRow> + '_ {
        self.rows.iter().filter(|row| row.case_name.is_some())
    }
}

/// One data row from an `Examples:` block.
///
/// The label is `Some` exactly when the row generates a case. It is allocated
/// in source order before tag filtering, so a surviving row keeps its suffix
/// even when earlier rows are removed.
#[derive(Clone, Debug)]
pub(crate) struct BlockRow {
    /// Values from the row's cells, aligned with the owning block's headers.
    cells: Vec<String>,
    /// Label emitted as `#[case::<label>(...)]`, or `None` for an empty row.
    case_name: Option<String>,
    /// Scenario title with this row's placeholders substituted.
    display_name: String,
}

impl BlockRow {
    /// Build a row from its cells, allocated label, and display name.
    ///
    /// Callers outside extraction pass `None` only for an all-empty row, which
    /// generates no case.
    pub(crate) fn new(cells: Vec<String>, case_name: Option<String>, display_name: String) -> Self {
        Self {
            cells,
            case_name,
            display_name,
        }
    }

    /// Cell values aligned with the owning block's headers.
    pub(crate) fn cells(&self) -> &[String] { &self.cells }

    /// Scenario title rendered against this row's values.
    pub(crate) fn display_name(&self) -> &str { &self.display_name }

    /// The case label and cells to emit, when this row generates a case.
    pub(crate) fn as_case(&self) -> Option<(&str, &[String])> {
        self.case_name
            .as_deref()
            .map(|name| (name, self.cells.as_slice()))
    }
}

/// Every `Examples:` block declared by a scenario, in source order.
#[derive(Clone, Debug)]
pub(crate) struct ExampleTable {
    /// Blocks in declaration order, with tableless blocks retained.
    pub(crate) blocks: Vec<ExampleBlock>,
}

impl ExampleTable {
    /// Iterate the case-generating rows with their cells and effective tags.
    ///
    /// The tags travel with the row so tag filtering cannot separate a row from
    /// its metadata; callers that substitute steps use
    /// [`Self::cases_with_headers`] to reach the owning block's headers as
    /// well.
    pub(crate) fn cases(&self) -> impl Iterator<Item = (&[String], &[String])> + '_ {
        self.blocks.iter().flat_map(|block| {
            block
                .cases()
                .map(move |row| (row.cells(), block.tags.as_slice()))
        })
    }

    /// Iterate the case-generating rows with the headers of their own block.
    ///
    /// A row must be substituted against its own block's headers, because a
    /// later block may reorder columns or add a column no step uses.
    pub(crate) fn cases_with_headers(
        &self,
    ) -> impl Iterator<Item = (&ExampleBlock, &BlockRow)> + '_ {
        self.blocks
            .iter()
            .flat_map(|block| block.cases().map(move |row| (block, row)))
    }

    /// Iterate the case-generating rows with their cells, tags, and rendered
    /// display name.
    ///
    /// Every per-row runtime value — tags, step array, case index, and title —
    /// comes from this one sequence, so the hidden case index cannot pick one
    /// row's title and another row's steps.
    pub(crate) fn cases_with_names(
        &self,
    ) -> impl Iterator<Item = (&[String], &[String], &str)> + '_ {
        self.cases_with_headers()
            .map(|(block, row)| (row.cells(), block.tags.as_slice(), row.display_name()))
    }

    /// Returns whether any block contributes a case.
    pub(crate) fn has_cases(&self) -> bool { self.cases().next().is_some() }

    /// Keep only the blocks whose merged tags satisfy `keep`.
    ///
    /// Returns `false` without changing the table when no row matches; this
    /// preserves the no-match behaviour callers rely on for tag diagnostics.
    /// Blocks keep their own tags, so pruning one block cannot disturb the
    /// source identity of another.
    pub(crate) fn retain_rows_by_tags(&mut self, keep: impl Fn(&[String]) -> bool) -> bool {
        let kept: Vec<bool> = self
            .blocks
            .iter()
            .map(|block| !block.rows.is_empty() && keep(&block.tags))
            .collect();
        if !kept.contains(&true) {
            return false;
        }
        let mut matched = kept.into_iter();
        self.blocks.retain(|_| matched.next().unwrap_or(false));
        true
    }
}

/// Build a one-block table from headers and `(cells, label)` rows.
///
/// A test-support constructor for fixtures that only need a single block; the
/// rows carry no tags and an empty display name, which is all the consumers in
/// these tests read.
#[cfg(test)]
pub(crate) fn single_block_table(
    headers: &[&str],
    rows: &[(Vec<String>, Option<&str>)],
) -> ExampleTable {
    let rows = rows
        .iter()
        .map(|(cells, label)| BlockRow::new(cells.clone(), label.map(str::to_owned), String::new()))
        .collect();
    ExampleTable {
        blocks: vec![ExampleBlock {
            headers: headers.iter().map(|header| (*header).to_owned()).collect(),
            rows,
            tags: Vec::new(),
            ordinal: 0,
            line: 0,
            name: None,
        }],
    }
}

/// Build a one-block table whose block carries the supplied tags.
///
/// Like [`single_block_table`], but for fixtures that assert per-row tag
/// metadata: every case-generating row inherits `tags`.
#[cfg(test)]
pub(crate) fn tagged_block_table(
    headers: &[&str],
    tags: &[&str],
    rows: &[(Vec<String>, Option<&str>)],
) -> ExampleTable {
    let mut table = single_block_table(headers, rows);
    if let Some(block) = table.blocks.first_mut() {
        block.tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
    }
    table
}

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
    /// Next one-based, header-inclusive source row number.
    row_number: &'a mut usize,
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
        row_number,
    } = lowering;
    let tags = crate::parsing::tags::merge_tag_sets(base_tags, &examples.tags);
    let (headers, rows) = match examples.table.as_ref() {
        Some(table) => {
            let mut source_rows = table.rows.iter();
            let headers = source_rows.next().cloned().unwrap_or_default();
            let mut rows = Vec::new();
            for cells in source_rows {
                validate_row_width(cells, **row_number, headers.len())?;
                **row_number += 1;
                let display_name = render_display_name(scenario_name, &headers, cells);
                let case_name = cells
                    .iter()
                    .any(|cell| !cell.is_empty())
                    .then(|| namer.name(examples.name.as_deref(), cells));
                rows.push(BlockRow::new(cells.clone(), case_name, display_name));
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
    // Row numbers are header-inclusive and one-based: the first block's header
    // is row 1 and its first data row is row 2. Later blocks continue the count
    // so a diagnostic names the source row the reader sees.
    let mut row_number = 2usize;
    let mut lowering = OutlineLowering {
        base_tags,
        scenario_name: &scenario.name,
        namer: &mut namer,
        row_number: &mut row_number,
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
#[path = "examples/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "examples/example_pairs_properties.rs"]
mod example_pairs_properties;

#[cfg(test)]
#[path = "examples/row_alignment_properties.rs"]
mod row_alignment_properties;
