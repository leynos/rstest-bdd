//! Docstring span detection helpers.
//!
//! This module contains functions for locating docstring delimiters
//! (`"""` or `` ``` ``) and computing their spans within feature source text.

use gherkin::Span;

use super::FeatureSource;

/// Lightweight wrapper for trimmed line content during docstring scanning.
#[derive(Clone, Copy, Debug)]
pub(super) struct LineContent<'a>(&'a str);

impl<'a> LineContent<'a> {
    /// Wrap a borrowed line for docstring scanning.
    pub(super) fn new(line: &'a str) -> Self { Self(line) }

    /// Return the unmodified line content.
    pub(super) fn as_str(&self) -> &'a str { self.0 }

    /// Return the line content with leading whitespace removed.
    pub(super) fn trim_start(&self) -> &'a str { self.0.trim_start() }
}

impl AsRef<str> for LineContent<'_> {
    fn as_ref(&self) -> &str { self.0 }
}

/// Tracks the state whilst scanning for docstring delimiters.
#[derive(Debug)]
struct DocstringState {
    /// Delimiter opened by the most recent docstring line, if any.
    pending_delimiter: Option<&'static str>,
    /// Byte offset of the opening delimiter line.
    docstring_start: usize,
}

impl DocstringState {
    /// Create an empty docstring scan state.
    fn new() -> Self {
        Self {
            pending_delimiter: None,
            docstring_start: 0,
        }
    }
}

/// Cursor position and line content end boundary for docstring scanning.
#[derive(Debug, Clone, Copy)]
struct LineBounds {
    /// Byte offset where the line begins.
    cursor: usize,
    /// Byte offset where the line content ends, excluding any CR before LF.
    end: usize,
}

/// Find the span of a docstring starting after `start_from`.
///
/// Scans line-by-line for opening and closing docstring delimiters
/// (`"""` or `` ``` ``), returning the span from the opening delimiter
/// line to the closing delimiter line.
pub(super) fn find_docstring_span(source: FeatureSource<'_>, start_from: usize) -> Option<Span> {
    let cursor = advance_to_next_line_boundary(source, start_from)?;

    let mut state = DocstringState::new();
    let mut current_cursor = cursor;

    while current_cursor <= source.len() {
        let (line_trimmed, line_end) = extract_line_info(source, current_cursor)?;
        let content_end = if source
            .get(current_cursor..line_end)
            .is_some_and(|line| line.ends_with('\r'))
        {
            line_end.saturating_sub(1)
        } else {
            line_end
        };

        if let Some(span) = process_line_for_docstring(
            line_trimmed,
            LineBounds {
                cursor: current_cursor,
                end: content_end,
            },
            &mut state,
        ) {
            return Some(span);
        }

        if line_end == source.len() {
            break;
        }
        current_cursor = line_end.saturating_add(1);
    }
    None
}

/// Advance from a step span to the next line boundary.
fn advance_to_next_line_boundary(source: FeatureSource<'_>, start_from: usize) -> Option<usize> {
    if start_from > source.len() {
        return None;
    }
    let mut cursor = start_from.min(source.len());
    if let Some(next_newline) = source
        .get(cursor..source.len())
        .and_then(|tail| tail.find('\n'))
    {
        cursor = cursor.saturating_add(next_newline).saturating_add(1);
    }
    Some(cursor)
}

/// Extract trimmed line content and its end offset at a cursor position.
fn extract_line_info(source: FeatureSource<'_>, cursor: usize) -> Option<(LineContent<'_>, usize)> {
    let tail = source.get(cursor..source.len())?;
    let line_end = tail
        .find('\n')
        .map_or(source.len(), |idx| cursor.saturating_add(idx));
    let line = source.get(cursor..line_end)?;
    let line_trimmed = LineContent::new(line.trim_start());
    Some((line_trimmed, line_end))
}

/// Update docstring scan state for one line and return a completed span.
fn process_line_for_docstring(
    line_trimmed: LineContent<'_>,
    bounds: LineBounds,
    state: &mut DocstringState,
) -> Option<Span> {
    match state.pending_delimiter {
        None => record_docstring_opening(line_trimmed, bounds, state),
        Some(delim) => close_docstring_span(line_trimmed, delim, bounds, state),
    }
}

/// Record the opening delimiter of a docstring, if this line starts one.
///
/// Always returns `None`: an opening line never completes a span.
fn record_docstring_opening(
    line_trimmed: LineContent<'_>,
    bounds: LineBounds,
    state: &mut DocstringState,
) -> Option<Span> {
    if let Some(delim) = parse_docstring_delimiter(line_trimmed) {
        state.pending_delimiter = Some(delim);
        state.docstring_start = bounds.cursor;
    }
    None
}

/// Complete the docstring span when this line matches the closing delimiter.
fn close_docstring_span(
    line_trimmed: LineContent<'_>,
    delim: &'static str,
    bounds: LineBounds,
    state: &DocstringState,
) -> Option<Span> {
    matches_docstring_closing(line_trimmed, delim).then_some(Span {
        start: state.docstring_start,
        end: bounds.end,
    })
}

/// Identify a supported opening docstring delimiter on a line.
fn parse_docstring_delimiter(line_trimmed: LineContent<'_>) -> Option<&'static str> {
    if line_trimmed.as_str().starts_with("\"\"\"") {
        return Some("\"\"\"");
    }
    if line_trimmed.as_str().starts_with("```") {
        return Some("```");
    }
    None
}

/// Check whether a line contains only a matching closing delimiter.
fn matches_docstring_closing(line_trimmed: LineContent<'_>, delim: &'static str) -> bool {
    if !line_trimmed.as_str().starts_with(delim) {
        return false;
    }
    line_trimmed
        .as_str()
        .strip_prefix(delim)
        .is_some_and(|rest| rest.trim().is_empty())
}
