//! Allocation-free scanner over the caller's half-open search range.
//!
//! Every helper here inspects only bytes inside `search`; the scanner walks
//! forward through the range once and stops at its end, so the cost is linear
//! in the range length and nothing beyond the range is read. The pinned
//! parser appends a final LF to a source that lacks one, and the scanner
//! models that appended LF without reading past the range.
//!
//! The closing-fence rule mirrors `gherkin` 0.16's `docstring` grammar: the
//! body consumes characters until the matching fence run, while `nl()`
//! consumes a whole blank line or comment line so a fence inside a comment is
//! body text. The first matching fence is the only candidate closer; its line
//! must then hold only spaces, tabs, an optional `#` comment and a line ending
//! (or the end of the source), or the pinned parser rejects the DocString.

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

/// The closing fence and the end of the line it terminates.
pub(super) struct ClosingLine {
    /// Absolute end of the closing line body (excluding its line ending).
    pub(super) line_body_end: usize,
    /// The closing fence run.
    pub(super) fence: Range<usize>,
}

/// What the parser's `nl()` rule matches at a body position.
enum NewlineMatch {
    /// The `nl()` token ends at the given offset.
    Matched(usize),
    /// The candidate comment or CRLF line continues beyond the search range.
    Truncated,
    /// No `nl()` matches at this position.
    NoMatch,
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

/// Find the closing fence of the DocString opened at `opening`, inside
/// `search`.
///
/// The body scan starts immediately after the opening fence run, so a closing
/// fence may lie on the opener line, after body text on a later line, or on a
/// line of its own. A fence run is a candidate only at the position the pinned
/// grammar's body loop stops at: runs inside a comment line or a blank line
/// are consumed by `nl()` as body text.
///
/// # Errors
///
/// Returns [`DocStringScanError::MissingClosingFence`] when no matching fence
/// run fits inside `search`, and [`DocStringScanError::InvalidClosingFence`]
/// for the first matching fence when the rest of its line is not spaces, tabs,
/// an optional `#` comment and a line ending (or the source end). The scanner
/// never skips an invalid candidate to recover a later fence.
pub(super) fn find_closing(
    source: &str,
    opening: &OpeningLine,
    search: &Range<usize>,
) -> Result<ClosingLine, DocStringScanError> {
    let missing = || DocStringScanError::MissingClosingFence {
        opener: opening.fence_start,
        fence: opening.fence,
    };
    let fence = opening.fence.as_str();
    let fence_len = fence.len();
    let mut cursor = opening.fence_start + fence_len;
    loop {
        let candidate_end = cursor.saturating_add(fence_len);
        if candidate_end > search.end {
            return Err(missing());
        }
        if source.get(cursor..candidate_end) == Some(fence) {
            return close_at(source, opening, search, cursor);
        }
        match match_nl(source, cursor, search.end) {
            NewlineMatch::Matched(next) => cursor = next,
            NewlineMatch::Truncated => return Err(missing()),
            NewlineMatch::NoMatch => {
                let width = source
                    .get(cursor..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(1, char::len_utf8);
                let next = cursor.saturating_add(width);
                let inside = source
                    .get(cursor..next)
                    .is_some_and(|slice| slice.chars().count() == 1);
                if !inside || next > search.end {
                    return Err(missing());
                }
                cursor = next;
            }
        }
    }
}

/// Validate the first candidate closing fence at `fence_start`.
///
/// Returns the closing line when the text after the fence on its line is
/// spaces or tabs, optionally followed by a `#` comment before the line
/// ending, or spaces and tabs at the source end. A range that ends before the
/// closing line ends reports a missing fence; any other trailing text reports
/// an invalid closing fence.
fn close_at(
    source: &str,
    opening: &OpeningLine,
    search: &Range<usize>,
    fence_start: usize,
) -> Result<ClosingLine, DocStringScanError> {
    let missing = || DocStringScanError::MissingClosingFence {
        opener: opening.fence_start,
        fence: opening.fence,
    };
    let fence_end = fence_start + opening.fence.as_str().len();
    let rest = source.get(fence_start..search.end).ok_or_else(missing)?;
    let (body_len, has_newline) =
        closing_line_body(rest, search.end == source.len()).ok_or_else(missing)?;
    let line_body_end = fence_start + body_len;
    let trailing = source
        .get(fence_end..line_body_end)
        .ok_or_else(missing)?
        .trim_start_matches([' ', '\t']);
    let is_comment = trailing.starts_with('#');
    if trailing.is_empty() || (is_comment && has_newline) {
        return Ok(ClosingLine {
            line_body_end,
            fence: fence_start..fence_end,
        });
    }
    Err(DocStringScanError::InvalidClosingFence {
        offset: fence_start,
        fence: opening.fence,
    })
}

/// The closing line's body length and whether the parser sees a line ending.
///
/// `rest` starts at the closing fence and ends at `search.end`. Returns
/// `None` when the range ends in the middle of the closing line. At the
/// source end a missing final LF is modelled as appended; a trailing CR pairs
/// with that appended LF as a CRLF line ending.
fn closing_line_body(rest: &str, at_source_end: bool) -> Option<(usize, bool)> {
    match rest.find('\n') {
        Some(index) => {
            let before = rest.get(..index).unwrap_or("");
            let body_len = if before.ends_with('\r') {
                before.len().saturating_sub(1)
            } else {
                index
            };
            Some((body_len, true))
        }
        None if at_source_end => {
            let body_len = if rest.ends_with('\r') {
                rest.len().saturating_sub(1)
            } else {
                rest.len()
            };
            Some((body_len, true))
        }
        None => None,
    }
}

/// Match the parser's `nl()` rule at `start`, bounded by `limit`.
///
/// `nl()` is an optional comment line (leading spaces or tabs, `#`, then any
/// characters up to the line ending) together with `nl0()` (`\r?\n`), or
/// `nl0()` alone. A comment line is only recognized when `#` is reached before
/// `limit`; a comment whose `#` lies at or past `limit` is outside the range,
/// and `nl0()` fails on the spaces or tabs that precede it so the body loop
/// steps into them one at a time. A comment line or CRLF cut by `limit` is
/// reported as [`NewlineMatch::Truncated`]. At the source end the parser's
/// appended LF completes a comment or a trailing CR without the scanner
/// reading past the range.
fn match_nl(source: &str, start: usize, limit: usize) -> NewlineMatch {
    let bytes = source.as_bytes();
    let mut comment_start = start;
    while comment_start < limit && matches!(bytes.get(comment_start), Some(b' ' | b'\t')) {
        comment_start = comment_start.saturating_add(1);
    }
    if bytes.get(comment_start) == Some(&b'#') {
        return match_comment_line(bytes, comment_start.saturating_add(1), limit, source.len());
    }
    match_nl0(bytes, start, limit, source.len())
}

/// Match the rest of a comment line after its `#`, then its line ending.
fn match_comment_line(
    bytes: &[u8],
    mut cursor: usize,
    limit: usize,
    source_len: usize,
) -> NewlineMatch {
    loop {
        if cursor == limit {
            return if limit == source_len {
                NewlineMatch::Matched(limit)
            } else {
                NewlineMatch::Truncated
            };
        }
        match bytes.get(cursor) {
            Some(b'\n') => return NewlineMatch::Matched(cursor.saturating_add(1)),
            Some(b'\r') => {
                let next = cursor.saturating_add(1);
                if next < limit {
                    if bytes.get(next) == Some(&b'\n') {
                        return NewlineMatch::Matched(next.saturating_add(1));
                    }
                    cursor = next;
                } else if limit == source_len {
                    return NewlineMatch::Matched(limit);
                } else {
                    return NewlineMatch::Truncated;
                }
            }
            Some(_) => cursor = cursor.saturating_add(1),
            None => return NewlineMatch::NoMatch,
        }
    }
}

/// Match `nl0()` (`\r?\n`) at `start`, modelling the parser's appended LF.
fn match_nl0(bytes: &[u8], start: usize, limit: usize, source_len: usize) -> NewlineMatch {
    match bytes.get(start) {
        Some(b'\n') => NewlineMatch::Matched(start.saturating_add(1)),
        Some(b'\r') => {
            let next = start.saturating_add(1);
            if next < limit {
                if bytes.get(next) == Some(&b'\n') {
                    NewlineMatch::Matched(next.saturating_add(1))
                } else {
                    NewlineMatch::NoMatch
                }
            } else if limit == source_len {
                NewlineMatch::Matched(limit)
            } else {
                NewlineMatch::Truncated
            }
        }
        _ => NewlineMatch::NoMatch,
    }
}
