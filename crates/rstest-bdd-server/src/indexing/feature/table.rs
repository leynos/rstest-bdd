//! Helpers for extracting spans from Gherkin data tables.
//!
//! The row grammar (unescaped separators, padding, empty cells, comments) is
//! owned by [`rstest_bdd_patterns::examples`], the same scanner the macro uses
//! for Examples width diagnostics. This module only maps region-relative byte
//! offsets onto the indexed source.

use gherkin::Span;
use rstest_bdd_patterns::examples::{Bounds, RowScan, scan_row};

use super::FeatureSource;
use crate::indexing::IndexedExamplesTable;

/// Extend a region-relative span onto the indexed source with checked
/// arithmetic.
///
/// Returns `None` when the span does not fit inside `source`, so a malformed
/// table cannot produce a span that would panic on slicing.
fn to_source_span(source: &str, base: usize, bounds: Bounds) -> Option<Span> {
    let start = base.checked_add(bounds.start)?;
    let end = base.checked_add(bounds.end)?;
    (start <= end && end <= source.len()).then_some(Span { start, end })
}

/// Extract byte spans for each header cell in a Gherkin Examples table.
///
/// The upstream `gherkin` AST stores the table contents but does not provide
/// per-cell spans. This helper scans the source text within the table span for
/// the first row the shared scanner frames, then returns the trimmed content
/// span of each cell.
///
/// `expected_pipes` is the number of delimiter pipes implied by the parsed
/// header row (one more than its cell count). It bounds how many cells are
/// returned so a trailing comment containing a pipe cannot be mistaken for
/// another cell.
///
/// Returns `None` when the source slice cannot be accessed or no header row
/// can be framed.
pub(super) fn extract_header_cell_spans(
    source: FeatureSource<'_>,
    table_span: Span,
    expected_pipes: usize,
) -> Option<Vec<Span>> {
    let table_text = source.get(table_span.start..table_span.end)?;
    let (header_row, header_line_start) = find_first_framed_row_line(table_text)
        .map(|(line, offset)| (line, table_span.start + offset))?;
    Some(split_table_header_cells(
        header_row,
        header_line_start,
        source,
        expected_pipes,
    ))
}

/// Find the first framed table row and its offset within a table slice.
///
/// A line is a candidate row when it starts, after padding, with a separator.
/// It must also be framed by the shared scanner, so a lookalike line that only
/// opens with a pipe (such as an unterminated sentence) is skipped rather
/// than misread as a header.
fn find_first_framed_row_line(table_text: &str) -> Option<(&str, usize)> {
    let mut offset = 0usize;
    for line in table_text.split_inclusive('\n') {
        let line_no_nl = line.strip_suffix('\n').unwrap_or(line);
        let line_no_cr = line_no_nl.strip_suffix('\r').unwrap_or(line_no_nl);
        if line_no_cr.trim_start_matches([' ', '\t']).starts_with('|')
            && scan_row(line_no_cr).cell_count().is_some()
        {
            return Some((line_no_cr, offset));
        }
        offset = offset.saturating_add(line.len());
    }
    None
}

/// Split a framed table row into spans for each cell's trimmed content.
fn split_table_header_cells(
    line: &str,
    global_line_start: usize,
    source: &str,
    expected_pipes: usize,
) -> Vec<Span> {
    let scan = scan_row(line);
    let Some(mut spans) = scan.cell_spans() else {
        return Vec::new();
    };
    if expected_pipes > 0 {
        spans.truncate(expected_pipes.saturating_sub(1));
    }
    spans
        .into_iter()
        .filter_map(|bounds| to_source_span(source, global_line_start, bounds))
        .collect()
}

impl IndexedExamplesTable {
    /// Byte spans for each data row in this Examples table.
    ///
    /// The `gherkin` AST exposes the Examples block span and parsed row
    /// values, but no per-row spans. This scans the indexed source for the
    /// pipe rows after the header row inside [`Self::span`], returning one
    /// span per data row from its first separator through its closing
    /// separator. That covers the full source row even when the parser
    /// truncates extra cells to the header width. Indentation and line endings
    /// are excluded. Blank and comment lines between rows are ignored,
    /// matching the parser.
    ///
    /// Returns an empty vector when the span falls outside `source` or when no
    /// header row is followed by framed pipe rows.
    ///
    /// # Examples
    ///
    /// ```
    /// use gherkin::Span;
    /// use rstest_bdd_server::indexing::{IndexedExampleColumn, IndexedExamplesTable};
    ///
    /// let source = "Examples:\n  | value |\n  | one   |\n";
    /// let table = IndexedExamplesTable {
    ///     span: Span {
    ///         start: 0,
    ///         end: source.len(),
    ///     },
    ///     columns: vec![IndexedExampleColumn {
    ///         name: "value".to_owned(),
    ///         span: Span { start: 14, end: 19 },
    ///     }],
    /// };
    ///
    /// let rows = table.data_row_spans(source);
    /// assert_eq!(rows.len(), 1, "the table has one data row");
    /// assert_eq!(
    ///     &source[rows[0].start..rows[0].end],
    ///     "| one   |",
    ///     "the span covers the full row",
    /// );
    /// ```
    #[must_use]
    pub fn data_row_spans(&self, source: &str) -> Vec<Span> {
        let Some(table_text) = source.get(self.span.start..self.span.end) else {
            return Vec::new();
        };
        data_row_spans_in(table_text, self.span.start, source)
    }
}

/// Scan framed pipe rows after the header within a table slice.
fn data_row_spans_in(table_text: &str, base: usize, source: &str) -> Vec<Span> {
    let mut lines = table_lines(table_text);
    let has_header = lines
        .find(|(line, _)| is_pipe_row(line) && scan_row(line).cell_count().is_some())
        .is_some();
    if !has_header {
        return Vec::new();
    }
    let mut spans = Vec::new();
    for (line, offset) in lines {
        if is_ignored_table_line(line) {
            continue;
        }
        if !is_pipe_row(line) {
            break;
        }
        let Some(line_start) = base.checked_add(offset) else {
            continue;
        };
        if let Some(span) = row_span(line, line_start, source) {
            spans.push(span);
        }
    }
    spans
}

/// Yield each table line without its line ending and its byte offset.
fn table_lines(table_text: &str) -> impl Iterator<Item = (&str, usize)> {
    let mut offset = 0usize;
    table_text.split_inclusive('\n').map(move |line| {
        let line_no_nl = line.strip_suffix('\n').unwrap_or(line);
        let line_no_cr = line_no_nl.strip_suffix('\r').unwrap_or(line_no_nl);
        let line_offset = offset;
        offset = offset.saturating_add(line.len());
        (line_no_cr, line_offset)
    })
}

/// Whether a line is a pipe-delimited table row.
fn is_pipe_row(line: &str) -> bool { line.trim_start_matches([' ', '\t']).starts_with('|') }

/// Whether a line between table rows is blank or a comment.
fn is_ignored_table_line(line: &str) -> bool {
    let trimmed = line.trim_start_matches([' ', '\t']);
    trimmed.is_empty() || trimmed.starts_with('#')
}

/// Span from a row's opening separator through its closing separator.
///
/// The row is scanned once by the shared scanner; the span covers from the
/// first separator through the last separator that closes the row before any
/// comment, so a pipe inside a comment cannot extend the row and extra cells
/// the parser truncated remain inside it.
fn row_span(line: &str, global_line_start: usize, source: &str) -> Option<Span> {
    let scan = scan_row(line);
    let separators = scan.separators();
    let first = *separators.first()?;
    let closing = closing_separator(&scan, separators)?;
    let bounds = Bounds::new(first, closing.checked_add(1)?);
    to_source_span(source, global_line_start, bounds)
}

/// The last separator whose tail is padding and an optional comment.
///
/// A trailing comment can itself contain unescaped pipes, so the closing
/// separator is the last one whose remaining tail starts a comment rather
/// than the last pipe on the line.
fn closing_separator<'a>(scan: &RowScan<'a>, separators: &[usize]) -> Option<usize> {
    if separators.len() < 2 {
        return None;
    }
    separators.iter().copied().rev().find(|&candidate| {
        let rest = scan
            .row()
            .get(candidate.saturating_add(1)..)
            .unwrap_or_default()
            .trim_start_matches([' ', '\t']);
        rest.is_empty() || rest.starts_with('#')
    })
}
