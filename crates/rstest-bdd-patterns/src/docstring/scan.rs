//! Allocation-free line scanner over the caller's half-open search range.
//!
//! Every helper here inspects only bytes inside `search`; the scanner walks
//! forward through the range once and stops at its end, so the cost is linear
//! in the range length and nothing beyond the range is read.

use std::ops::Range;

use super::{DocStringScanError, Fence};

/// The fence line found by the scanner.
pub(super) struct OpeningLine {
    /// Absolute start of the opening line.
    pub(super) line_start: usize,
    /// Absolute start of the fence run after the indentation.
    pub(super) fence_start: usize,
    /// Absolute end of the line body, before its line ending.
    pub(super) line_body_end: usize,
    /// Absolute end of the opening line, including its line ending.
    pub(super) line_end: usize,
    /// The fence family.
    pub(super) fence: Fence,
}

/// The closing fence line and its fence range.
pub(super) struct ClosingLine {
    /// Absolute start of the closing line.
    pub(super) line_start: usize,
    /// Absolute end of the closing line body (excluding its line ending).
    pub(super) line_body_end: usize,
    /// The closing fence run.
    pub(super) fence: Range<usize>,
}

/// A source line's start and end offsets in the text it came from.
///
/// `end` includes the line's ending when present, so it doubles as the start
/// of the next line.
fn lines(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut offset = 0usize;
    std::iter::from_fn(move || {
        if offset >= text.len() {
            return None;
        }
        let start = offset;
        let end = text
            .get(offset..)?
            .find('\n')
            .map_or(text.len(), |index| offset + index + 1);
        offset = end;
        Some((start, end))
    })
}

/// Strip the line ending from a single source line.
pub(super) fn without_line_ending(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

/// Return the absolute offset of the first non-trivia line in `window`.
///
/// Blank lines and comment lines (leading spaces or tabs followed by `#`) are
/// skipped. `None` means the window held only trivia.
pub(super) fn first_statement_line(window: &str, base: usize) -> Option<usize> {
    lines(window).find_map(|(start, end)| {
        let body = without_line_ending(window.get(start..end).unwrap_or(""));
        let trimmed = body.trim_start_matches([' ', '\t']);
        (!trimmed.is_empty() && !trimmed.starts_with('#')).then_some(base + start)
    })
}

/// Parse the line at `line_start` as a DocString opener, looking only at
/// bytes before `search_end`.
///
/// The opening line is truncated at `search_end`, so a short search range
/// cannot read a suffix that continues beyond it. Returns `None` when the
/// line does not begin with a fence after indentation.
pub(super) fn parse_opening(
    source: &str,
    line_start: usize,
    search_end: usize,
) -> Option<OpeningLine> {
    let rest = source.get(line_start..search_end)?;
    let (_, end) = lines(rest).next()?;
    let line_end = line_start + end;
    let body = without_line_ending(source.get(line_start..line_end)?);
    let (fence, _) = Fence::from_opening_line(body)?;
    let trimmed = body.trim_start_matches([' ', '\t']);
    let fence_start = line_start + (body.len() - trimmed.len());
    Some(OpeningLine {
        line_start,
        fence_start,
        line_body_end: line_start + body.len(),
        line_end,
        fence,
    })
}

/// Build a range whose bounds lie inside `outer` and inside `source`.
pub(super) fn range_within(
    source: &str,
    outer: &Range<usize>,
    start: usize,
    end: usize,
) -> Option<Range<usize>> {
    (start <= end && start >= outer.start && end <= outer.end && source.get(start..end).is_some())
        .then_some(start..end)
}

/// Find the matching closing fence line after the opening line, inside
/// `search`.
pub(super) fn find_closing(
    source: &str,
    opening: &OpeningLine,
    search: &Range<usize>,
) -> Result<ClosingLine, DocStringScanError> {
    let missing = DocStringScanError::MissingClosingFence {
        opener: opening.fence_start,
        fence: opening.fence,
    };
    let remaining = source.get(opening.line_end..search.end).ok_or(missing)?;
    for (start, end) in lines(remaining) {
        let line_start = opening.line_end + start;
        let line_end = opening.line_end + end;
        let raw = source.get(line_start..line_end).ok_or(missing)?;
        let body = without_line_ending(raw);
        let trimmed = body.trim_start_matches([' ', '\t']);
        if !opening.fence.closes(trimmed) {
            continue;
        }
        let fence_start = line_start + (body.len() - trimmed.len());
        let fence_end = fence_start + opening.fence.as_str().len();
        let fence = range_within(source, search, fence_start, fence_end).ok_or(missing)?;
        return Ok(ClosingLine {
            line_start,
            line_body_end: line_start + body.len(),
            fence,
        });
    }
    Err(missing)
}
