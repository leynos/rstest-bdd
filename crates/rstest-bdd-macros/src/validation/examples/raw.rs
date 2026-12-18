//! Raw-source width validation for Examples tables.
//!
//! Parsed `gherkin::Table` rows cannot reveal a surplus source cell because
//! the parser truncates every row to the header width. The checks here read
//! the source instead: successful parses use the parser's recorded table
//! spans, while a failed parse falls back to scanning `Examples:` blocks.
//! Both paths count only unescaped `|` delimiters and ignore a trailing
//! comment after the closing delimiter.

use proc_macro2::TokenStream;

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
    let feature_scenarios = feature.scenarios.iter();
    let rule_scenarios = feature.rules.iter().flat_map(|rule| rule.scenarios.iter());
    for scenario in feature_scenarios.chain(rule_scenarios) {
        for examples in &scenario.examples {
            if let Some(table) = &examples.table {
                validate_table_span(source, table)?;
            }
        }
    }
    Ok(())
}

/// Validate one parsed table against the source span the parser recorded.
fn validate_table_span(source: &str, table: &gherkin::Table) -> Result<(), TokenStream> {
    let Some(table_source) = source.get(table.span.start..table.span.end) else {
        // A span outside the parsed source cannot substantiate a width error.
        return Ok(());
    };
    let span_line = line_number_at(source, table.span.start);
    // A table span can absorb trailing blank lines and comments through the
    // parser's newline rule. Only lines beginning with `|` are table rows, and
    // the first such line is the header row.
    let mut rows = table_source
        .lines()
        .enumerate()
        .filter(|(_, line)| line.trim_start_matches([' ', '\t']).starts_with('|'));
    let Some((header_offset, header)) = rows.next() else {
        return Ok(());
    };
    let table_line = span_line + header_offset;
    let Some(expected) = count_row_columns(header) else {
        return Ok(());
    };
    for (index, (_, row)) in rows.enumerate() {
        let Some(actual) = count_row_columns(row) else {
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

/// Check Examples tables in the raw text after the parser has rejected it.
///
/// Every `Examples:` heading is examined rather than only the first English
/// table, so a mismatch in a later block is still reported. A tableless block
/// or a block whose rows cannot be counted is left to the upstream parser
/// diagnostic instead of producing an unsupported width error.
pub(crate) fn validate_examples_in_feature_text(source: &str) -> Result<(), TokenStream> {
    let lines: Vec<&str> = source.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if line
            .trim_start_matches([' ', '\t'])
            .starts_with("Examples:")
        {
            validate_block_after_heading(&lines, index)?;
        }
    }
    Ok(())
}

/// Validate the first table following one `Examples:` heading.
fn validate_block_after_heading(lines: &[&str], heading_index: usize) -> Result<(), TokenStream> {
    let mut table_lines = Vec::new();
    let mut table_start = None;
    for (offset, line) in lines.iter().enumerate().skip(heading_index + 1) {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if trimmed.starts_with('|') {
            table_start.get_or_insert(offset);
            table_lines.push(*line);
            continue;
        }
        if table_start.is_some() || is_section_boundary(trimmed) {
            break;
        }
    }
    let Some(header) = table_lines.first() else {
        return Ok(());
    };
    let Some(expected) = count_row_columns(header) else {
        return Ok(());
    };
    let table_line = table_start.unwrap_or(heading_index + 1) + 1;
    for (index, row) in table_lines.iter().skip(1).enumerate() {
        let Some(actual) = count_row_columns(row) else {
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

/// Whether a line begins a new Gherkin section that ends a tableless block.
fn is_section_boundary(trimmed: &str) -> bool {
    [
        "Examples:",
        "Scenario:",
        "Scenario Outline:",
        "Scenario Template:",
        "Feature:",
        "Rule:",
        "Background:",
    ]
    .iter()
    .any(|keyword| trimmed.starts_with(keyword))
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

/// Convert a byte offset in `source` to a one-based line number.
fn line_number_at(source: &str, offset: usize) -> usize {
    source.get(..offset).map_or(1, |prefix| {
        prefix.bytes().filter(|byte| *byte == b'\n').count() + 1
    })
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
