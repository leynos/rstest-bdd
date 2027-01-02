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
//! (or the end of the source), or the pinned parser rejects the DocString. The
//! parser's `nl_eof()` also consumes spaces or tabs without requiring a line
//! ending, so a range that ends after such a run can stop where a following
//! AST element (a sibling step, table or container) begins on the same line.
//! The same rule lets a scenario or rule tag list follow the closing fence on
//! its line: `nl_eof()` consumes the separating space and the outer grammar
//! parses `@tag` before `Examples:`.

use std::ops::Range;

pub(super) use newline::{NewlineMatch, match_nl};

use super::{DocStringScanError, Fence};

#[path = "scan/newline.rs"]
mod newline;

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
#[derive(Debug)]
pub(super) struct ClosingLine {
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
/// an optional `#` comment and a line ending (or the source end, or a space
/// and tab run at the range end where the next AST element begins). The
/// scanner never skips an invalid candidate to recover a later fence.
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
            NewlineMatch::NoMatch(resume) => {
                cursor =
                    next_body_position(source, cursor, resume, search.end).ok_or_else(missing)?;
            }
        }
    }
}

/// The next body position after a cursor that matched nothing.
///
/// A leading space or tab run cannot hold a fence start or a later `nl()`
/// match, so the scan jumps to its end in one step instead of rescanning the
/// tail at each position. Otherwise the cursor advances by one character,
/// staying inside `source` and `search_end`; `None` means the range ended.
pub(super) fn next_body_position(
    source: &str,
    cursor: usize,
    resume: usize,
    search_end: usize,
) -> Option<usize> {
    if resume > cursor {
        return Some(resume);
    }
    let width = source
        .get(cursor..)
        .and_then(|rest| rest.chars().next())
        .map_or(1, char::len_utf8);
    let next = cursor.saturating_add(width);
    let inside = source
        .get(cursor..next)
        .is_some_and(|slice| slice.chars().count() == 1);
    (inside && next <= search_end).then_some(next)
}

/// Validate the first candidate closing fence at `fence_start`.
///
/// Returns the closing line when the text after the fence on its line is
/// spaces or tabs, optionally followed by a `#` comment before the line
/// ending, or spaces and tabs at the source end. A range that ends before the
/// closing line ends reports a missing fence, except when only spaces and tabs
/// follow the fence up to the range end, or a tag list follows whitespace at a
/// mid-source range end: the parser's `nl_eof()` consumes the separating
/// whitespace without a line ending, so a following AST element or a
/// scenario/rule tag list may begin there on the same line and the block ends
/// where that follower starts. Any other trailing text reports an invalid
/// closing fence.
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
    let tail = source.get(fence_end..search.end).ok_or_else(missing)?;
    let bytes = tail.as_bytes();
    let Some(ending) = classify_closing_tail(bytes, search.end == source.len()) else {
        return Err(missing());
    };
    let line_body_end = fence_end + ending.len;
    if accepts_closing_tail(bytes.get(..ending.len).ok_or_else(missing)?, &ending) {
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

/// Whether the closing line's body is accepted by the pinned parser.
///
/// Spaces or tabs alone are accepted; a `#` comment is accepted only when the
/// parser sees a line ending to terminate it.
fn accepts_closing_tail(body: &[u8], ending: &ClosingEnding) -> bool {
    let trailing = trim_spaces_and_tabs(body);
    trailing.is_empty() || (trailing.first() == Some(&b'#') && ending.has_newline)
}

/// Remove leading ASCII spaces and tabs from `bytes`.
fn trim_spaces_and_tabs(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    bytes.get(start..).unwrap_or(&[])
}

/// The length of the spaces or tabs before a same-line tag follower.
///
/// Returns `None` unless `tail` begins with at least one space or tab and
/// then a `@` followed by a tag character (any non-whitespace character other
/// than `@`, matching the grammar's `tag_char`). A closing fence followed by
/// such a tag list before `Examples:` or a following scenario or rule is
/// accepted by the pinned parser: `nl_eof()` consumes the separating
/// whitespace and the outer grammar reads the tags. The block ends before the
/// tags, at the follower.
fn tag_follower_len(tail: &[u8]) -> Option<usize> {
    let leading = tail
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    let rest = tail.get(leading..)?;
    let text = std::str::from_utf8(rest).ok()?;
    let mut chars = text.chars();
    let at = chars.next()?;
    let tag_char = chars.next()?;
    (leading > 0 && at == '@' && !tag_char.is_whitespace() && tag_char != '@').then_some(leading)
}

/// The end of a closing fence's body inside the range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ClosingEnding {
    /// Tail bytes from the fence end to the end of the line body.
    len: usize,
    /// Whether the parser sees a line ending there.
    has_newline: bool,
}

/// Classify the bytes after a closing fence up to the range end.
///
/// `tail` starts immediately after the fence run and ends at `search.end`. At
/// the source end a missing final LF is modelled as appended; a trailing CR
/// pairs with that appended LF as a CRLF line ending. At a mid-source range
/// end a tag list after the separating whitespace is a follower: the parser's
/// `nl_eof()` consumes the space and the outer grammar reads the tags before
/// `Examples:`, a scenario or a rule, so the closing body ends before the
/// tags. Otherwise a range that ends after a run of spaces or tabs with no
/// line ending is also a complete closing body: `nl_eof()` consumes such a
/// run, and a following AST element may start at the range end on the same
/// line. `None` means the range ends inside the closing line (inside a comment
/// or after a bare CR) or directly after the fence with no trailing bytes to
/// judge.
fn classify_closing_tail(tail: &[u8], at_source_end: bool) -> Option<ClosingEnding> {
    if !at_source_end && let Some(len) = tag_follower_len(tail) {
        return Some(ClosingEnding {
            len,
            has_newline: false,
        });
    }
    if let Some(ending) = newline_ending(tail) {
        return Some(ending);
    }
    if at_source_end {
        return Some(ClosingEnding {
            len: before_trailing_cr(tail),
            has_newline: true,
        });
    }
    let is_whitespace = !tail.is_empty() && trim_spaces_and_tabs(tail).is_empty();
    is_whitespace.then_some(ClosingEnding {
        len: tail.len(),
        has_newline: false,
    })
}

/// The first LF-terminated line body in `tail`, with a trailing CR removed.
fn newline_ending(tail: &[u8]) -> Option<ClosingEnding> {
    let index = tail.iter().position(|byte| *byte == b'\n')?;
    let has_cr = index > 0 && tail.get(index.saturating_sub(1)) == Some(&b'\r');
    let len = if has_cr {
        index.saturating_sub(1)
    } else {
        index
    };
    Some(ClosingEnding {
        len,
        has_newline: true,
    })
}

/// The length of `tail` with a final CR removed.
fn before_trailing_cr(tail: &[u8]) -> usize {
    if tail.last() == Some(&b'\r') {
        tail.len().saturating_sub(1)
    } else {
        tail.len()
    }
}
