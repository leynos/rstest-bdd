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
///
/// The parser rejected the source, so the fallback replaces its error only
/// when the data supports one reading: exactly one malformed content block.
/// Two or more malformed blocks are ambiguous and leave the parser error
/// intact.
pub(crate) fn validate_examples_in_feature_text(source: &str) -> Result<(), TokenStream> {
    let raw = RawSource::new(SourceText::new(source));
    let findings: Vec<BlockFinding> = raw
        .examples_headings()
        .into_iter()
        .filter_map(|heading_index| block_finding(&raw, heading_index))
        .collect();
    if let [finding] = findings.as_slice() {
        return finding.clone().into_result();
    }
    Ok(())
}

/// One width mismatch found in a recovered Examples block.
#[derive(Clone)]
struct BlockFinding {
    /// One-based line of the block's header row.
    table_line: usize,
    /// One-based header-inclusive local row.
    local_row: usize,
    /// Width of the malformed row.
    actual: usize,
    /// Width of the header.
    expected: usize,
}

impl BlockFinding {
    /// Convert the finding into the compiler diagnostic.
    fn into_result(self) -> Result<(), TokenStream> {
        Err(malformed_table_error(
            self.table_line,
            self.local_row,
            self.actual,
            self.expected,
        ))
    }
}

/// Collect and check the table following one `Examples:` heading.
///
/// Blank and comment lines inside the table are skipped rather than ending
/// it, so a short row after either still produces the documented width
/// diagnostic. A closed `DocString` between table rows is not part of a table.
fn block_finding(source: &RawSource<'_>, heading_index: usize) -> Option<BlockFinding> {
    let table = collect_table_lines(source, heading_index)?;
    table_finding(table.first_line, &table.rows)
}

/// Validate every data row in `rows` against the header width.
fn validate_table_rows(table_line: usize, rows: &[LineText<'_>]) -> Result<(), TokenStream> {
    match table_finding(table_line, rows) {
        Some(finding) => finding.into_result(),
        None => Ok(()),
    }
}

/// Return the first width mismatch in `rows`, if any.
fn table_finding(table_line: usize, rows: &[LineText<'_>]) -> Option<BlockFinding> {
    let header = rows.first()?;
    let expected = count_row_columns(header.as_str())?;
    rows.iter().skip(1).enumerate().find_map(|(index, row)| {
        let actual = count_row_columns(row.as_str())?;
        (actual != expected).then_some(BlockFinding {
            table_line,
            local_row: index + 2,
            actual,
            expected,
        })
    })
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

/// Count the cells in one table row using the shared escape-aware scanner.
///
/// Gherkin rows are `| cell | cell |`, optionally padded and followed by a
/// `#` comment. A backslash escapes the next byte, and a trailing comment may
/// contain unescaped pipes. The row grammar, including how the closing
/// separator is chosen, is owned by `rstest_bdd_patterns::examples`; the
/// macro only asks for the logical cell count of a framed row.
pub(super) fn count_row_columns(line: &str) -> Option<usize> {
    rstest_bdd_patterns::examples::scan_row(line).cell_count()
}

/// Build the width-mismatch diagnostic for a source table.
fn malformed_table_error(
    table_line: usize,
    local_row: usize,
    actual: usize,
    expected: usize,
) -> TokenStream {
    let message = format!(
        "Malformed Examples table at line {table_line}: row {local_row} \
         has {actual} columns, expected {expected}"
    );
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), message))
}
