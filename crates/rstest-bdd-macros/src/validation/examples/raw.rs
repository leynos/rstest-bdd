//! Raw-source width validation for Examples tables.
//!
//! Parsed `gherkin::Table` rows cannot reveal a surplus source cell because
//! the parser truncates every row to the header width. The checks here read
//! the source instead: successful parses use the parser's recorded table
//! spans, while a failed parse falls back to scanning substantiated
//! `Examples:` blocks. The fallback ignores closed `DocStrings` and comment
//! lines, keeps rows separated by blank or comment lines in the same table,
//! and both paths count only unescaped `|` delimiters and ignore a trailing
//! comment after the closing delimiter.

mod source;

use proc_macro2::TokenStream;
use source::{LineText, RawSource, SourceText};

use crate::utils::errors::error_to_tokens;

/// Validate the raw source of every parsed Examples table.
///
/// The walk covers feature-level scenarios and scenarios owned by a `Rule:`,
/// because both can declare Examples tables. `source` must be the same text
/// the feature was parsed from, since table spans index it directly.
pub(crate) fn validate_example_table_spans(
    source: &str,
    feature: &gherkin::Feature,
) -> Result<(), TokenStream> {
    let text = SourceText::new(source);
    let feature_scenarios = feature.scenarios.iter();
    let rule_scenarios = feature.rules.iter().flat_map(|rule| rule.scenarios.iter());
    for scenario in feature_scenarios.chain(rule_scenarios) {
        for examples in &scenario.examples {
            if let Some(table) = &examples.table {
                validate_table_span(text, table)?;
            }
        }
    }
    Ok(())
}

/// Validate one parsed table against the source span the parser recorded.
fn validate_table_span(text: SourceText<'_>, table: &gherkin::Table) -> Result<(), TokenStream> {
    let Some(table_source) = text.slice(table.span.start, table.span.end) else {
        // A span outside the parsed source cannot substantiate a width error.
        return Ok(());
    };
    let span_line = text.line_number_at(table.span.start);
    // A table span can absorb trailing blank lines and comments through the
    // parser's newline rule. Only lines beginning with `|` are table rows, and
    // the first such line is the header row.
    let rows: Vec<(usize, LineText<'_>)> = table_source
        .lines()
        .enumerate()
        .map(|(offset, line)| (span_line + offset, LineText::new(line)))
        .filter(|(_, line)| line.is_table_row())
        .collect();
    let Some(header_line) = rows.first().map(|(line, _)| *line) else {
        return Ok(());
    };
    let lines: Vec<LineText<'_>> = rows.into_iter().map(|(_, line)| line).collect();
    validate_table_rows(header_line, &lines)
}

/// Check Examples tables in the raw text after the parser has rejected it.
///
/// Every substantiated Examples heading is examined rather than only the
/// first English table, so a mismatch in a later block is still reported. A
/// heading outside a scenario, inside a closed `DocString`, or in a comment is
/// not an Examples table; a tableless block or a block whose rows cannot be
/// counted is left to the upstream parser diagnostic instead of producing an
/// unsupported width error.
pub(crate) fn validate_examples_in_feature_text(source: &str) -> Result<(), TokenStream> {
    let raw = RawSource::new(SourceText::new(source));
    for heading_index in raw.examples_headings() {
        validate_block_after_heading(&raw, heading_index)?;
    }
    Ok(())
}

/// Validate the first table following one `Examples:` heading.
///
/// Blank and comment lines inside the table are skipped rather than ending
/// it, so a short row after either still produces the documented width
/// diagnostic. A closed `DocString` between table rows is not part of a table.
fn validate_block_after_heading(
    source: &RawSource<'_>,
    heading_index: usize,
) -> Result<(), TokenStream> {
    let Some(table) = collect_table_lines(source, heading_index) else {
        return Ok(());
    };
    validate_table_rows(table.first_line, &table.rows)
}

/// Validate every data row in `rows` against the header width.
fn validate_table_rows(table_line: usize, rows: &[LineText<'_>]) -> Result<(), TokenStream> {
    let Some(header) = rows.first() else {
        return Ok(());
    };
    let Some(expected) = count_row_columns(header.as_str()) else {
        return Ok(());
    };
    for (index, row) in rows.iter().skip(1).enumerate() {
        let Some(actual) = count_row_columns(row.as_str()) else {
            continue;
        };
        if actual != expected {
            return Err(malformed_table_error(
                table_line,
                index + 2,
                actual,
                expected,
            ));
        }
    }
    Ok(())
}

/// What the fallback scan should do with one candidate line.
enum TableScan {
    /// Record the line as part of the current table.
    Row,
    /// Keep scanning without ending the table.
    Skip,
    /// End the scan for this Examples block.
    Stop,
}

/// The table rows collected after one Examples heading.
struct CollectedTable<'a> {
    /// One-based line number of the first table row.
    first_line: usize,
    /// Trimmed table rows, with the header first.
    rows: Vec<LineText<'a>>,
}

/// Decide how one line after an Examples heading affects the table scan.
fn table_scan_action(line: LineText<'_>, visible: bool, started: bool) -> TableScan {
    if !visible {
        return if started {
            TableScan::Stop
        } else {
            TableScan::Skip
        };
    }
    if line.is_blank_or_comment() {
        return TableScan::Skip;
    }
    if line.is_table_row() {
        return TableScan::Row;
    }
    if started || line.is_section_boundary() {
        return TableScan::Stop;
    }
    TableScan::Skip
}

/// Collect the table rows that follow one Examples heading.
fn collect_table_lines<'a>(
    source: &RawSource<'a>,
    heading_index: usize,
) -> Option<CollectedTable<'a>> {
    let mut first_line = None;
    let mut rows = Vec::new();
    for (offset, line) in source
        .lines()
        .iter()
        .copied()
        .enumerate()
        .skip(heading_index + 1)
    {
        match table_scan_action(line, source.is_visible(offset), first_line.is_some()) {
            TableScan::Row => {
                first_line.get_or_insert(offset);
                rows.push(line);
            }
            TableScan::Skip => {}
            TableScan::Stop => break,
        }
    }
    first_line.map(|line| CollectedTable {
        first_line: line + 1,
        rows,
    })
}

/// Count the cells in one table row without counting escaped pipes or a
/// trailing comment after the closing delimiter.
///
/// Gherkin rows are `| cell | cell |`, with each cell opened by `|` and the
/// row closed by a final `|`. A backslash escapes the next character, and
/// after the closing pipe optional spaces may precede a `#` comment. When a
/// trailing comment contains pipes, only the last pipe whose remainder is
/// empty or a comment can close the row.
pub(super) fn count_row_columns(line: &str) -> Option<usize> {
    let mut escaped = false;
    let mut pipes = Vec::new();
    for (index, character) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '|' => pipes.push(index),
            _ => {}
        }
    }
    let closing = pipes.iter().rposition(|&index| {
        let rest = line.get(index + 1..).unwrap_or("");
        let rest = rest.trim_start_matches([' ', '\t']);
        rest.is_empty() || rest.starts_with('#')
    })?;
    // The first pipe opens the first cell and the selected pipe closes the
    // last one, so a row with N cells has N + 1 pipes up to `closing`.
    (closing > 0).then_some(closing)
}

/// Build the width-mismatch diagnostic for a source table.
fn malformed_table_error(
    table_line: usize,
    local_row: usize,
    actual: usize,
    expected: usize,
) -> TokenStream {
    let message = format!(
        concat!(
            "Malformed Examples table at line {}: row {} ",
            "has {} columns, expected {}",
        ),
        table_line, local_row, actual, expected,
    );
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), message))
}
