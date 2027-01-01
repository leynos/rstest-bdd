//! Helpers for extracting spans from Gherkin data tables.

use gherkin::Span;

use super::FeatureSource;
use crate::indexing::IndexedExamplesTable;

/// Lightweight wrapper for trimmed line content during table scanning.
#[derive(Clone, Copy, Debug)]
struct LineContent<'a>(&'a str);

impl<'a> LineContent<'a> {
    /// Wrap a borrowed line for table scanning.
    fn new(line: &'a str) -> Self { Self(line) }

    /// Return the unmodified line content.
    fn as_str(&self) -> &'a str { self.0 }

    /// Return the line content with leading whitespace removed.
    fn trim_start(&self) -> &'a str { self.0.trim_start() }
}

impl AsRef<str> for LineContent<'_> {
    fn as_ref(&self) -> &str { self.0 }
}

/// Extract byte spans for each header cell in a Gherkin Examples table.
///
/// The upstream `gherkin` AST stores the table contents but does not provide
/// per-cell spans. This helper scans the source text within the table span,
/// locates the first pipe-delimited row, trims ASCII whitespace inside each
/// cell, and returns a byte span for each header cell's content.
///
/// `expected_pipes` is the number of delimiter pipes implied by the parsed
/// header row (one more than its cell count). It bounds the scan so a trailing
/// comment containing a pipe cannot be mistaken for another cell.
///
/// Returns `None` when the source slice cannot be accessed or when no header
/// row can be located.
pub(super) fn extract_header_cell_spans(
    source: FeatureSource<'_>,
    table_span: Span,
    expected_pipes: usize,
) -> Option<Vec<Span>> {
    let table_text = source.get(table_span.start..table_span.end)?;
    let (header_line, header_line_start) = find_first_table_row_line(table_text)
        .map(|(line, offset)| (line, table_span.start + offset))?;
    Some(split_table_header_cells(
        LineContent::new(header_line),
        header_line_start,
        expected_pipes,
    ))
}

/// Find the first pipe-delimited row and its offset within a table slice.
fn find_first_table_row_line(table_text: &str) -> Option<(&str, usize)> {
    let mut offset = 0usize;
    for line in table_text.split_inclusive('\n') {
        let line_no_nl = line.strip_suffix('\n').unwrap_or(line);
        let line_no_cr = line_no_nl.strip_suffix('\r').unwrap_or(line_no_nl);
        if LineContent::new(line_no_cr).trim_start().starts_with('|') {
            return Some((line_no_cr, offset));
        }
        offset = offset.saturating_add(line.len());
    }
    None
}

/// Split a table header row into spans for each cell's trimmed content.
fn split_table_header_cells(
    line: LineContent<'_>,
    global_line_start: usize,
    expected_pipes: usize,
) -> Vec<Span> {
    let bytes = line.as_str().as_bytes();
    let mut pipe_positions = unescaped_pipe_positions(bytes);
    if expected_pipes > 0 {
        pipe_positions.truncate(expected_pipes);
    }
    if pipe_positions.len() < 2 {
        return Vec::new();
    }

    pipe_positions
        .windows(2)
        .filter_map(|window| match *window {
            [left, right] => Some(header_cell_span(bytes, left, right, global_line_start)),
            _ => None,
        })
        .collect()
}

/// Byte offsets of every unescaped `|` in a table line.
fn unescaped_pipe_positions(bytes: &[u8]) -> Vec<usize> {
    let mut positions = Vec::new();
    let mut escaped = false;
    for (idx, byte) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match *byte {
            b'\\' => escaped = true,
            b'|' => positions.push(idx),
            _ => {}
        }
    }
    positions
}

/// Span of the trimmed cell between two adjacent pipes; an empty cell collapses
/// onto the right-hand pipe.
fn header_cell_span(bytes: &[u8], left: usize, right: usize, global_line_start: usize) -> Span {
    if right <= left + 1 {
        return Span {
            start: global_line_start + right,
            end: global_line_start + right,
        };
    }
    let (trimmed_start, trimmed_end) = trim_ascii_whitespace(bytes, left + 1, right);
    Span {
        start: global_line_start + trimmed_start,
        end: global_line_start + trimmed_end,
    }
}

/// Trim ASCII spaces and tabs from a byte range.
fn trim_ascii_whitespace(bytes: &[u8], mut start: usize, mut end: usize) -> (usize, usize) {
    while start < end && bytes.get(start).is_some_and(|b| is_ascii_space(*b)) {
        start = start.saturating_add(1);
    }
    while end > start
        && bytes
            .get(end.saturating_sub(1))
            .is_some_and(|b| is_ascii_space(*b))
    {
        end = end.saturating_sub(1);
    }
    (start, end)
}

/// Return whether a byte is an ASCII table-cell whitespace character.
fn is_ascii_space(b: u8) -> bool { matches!(b, b' ' | b'\t') }

impl IndexedExamplesTable {
    /// Byte spans for each data row in this Examples table.
    ///
    /// The `gherkin` AST exposes the Examples block span and parsed row
    /// values, but no per-row spans. This scans the indexed source for the
    /// pipe rows after the header row inside [`Self::span`], returning one
    /// span per data row from its first pipe through its last unescaped pipe.
    /// That covers the full source row even when the parser truncates extra
    /// cells to the header width. Indentation and line endings are excluded.
    /// Blank and comment lines between rows are ignored, matching the parser.
    ///
    /// Returns an empty vector when the span falls outside `source` or when no
    /// header row is followed by pipe rows.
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
        data_row_spans_in(table_text, self.span.start)
    }
}

/// Scan pipe rows after the header within a table slice.
fn data_row_spans_in(table_text: &str, base: usize) -> Vec<Span> {
    let mut lines = table_lines(table_text);
    if lines.find(|(line, _)| is_pipe_row(line)).is_none() {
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
        if let Some(span) = row_span(line, base.saturating_add(offset)) {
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
fn is_pipe_row(line: &str) -> bool { LineContent::new(line).trim_start().starts_with('|') }

/// Whether a line between table rows is blank or a comment.
fn is_ignored_table_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.is_empty() || trimmed.starts_with('#')
}

/// Span from a row's first pipe through its last unescaped pipe.
fn row_span(line: &str, global_line_start: usize) -> Option<Span> {
    let positions = unescaped_pipe_positions(line.as_bytes());
    let first = *positions.first()?;
    let closing = *positions.last()?;
    (closing > first).then_some(Span {
        start: global_line_start.saturating_add(first),
        end: global_line_start.saturating_add(closing.saturating_add(1)),
    })
}
