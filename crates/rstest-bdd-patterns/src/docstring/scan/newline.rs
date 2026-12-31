//! `nl()` and `nl0()` matching for the DocString body scanner.
//!
//! These helpers mirror the pinned `gherkin` grammar's newline rules inside a
//! caller-supplied byte range: a blank line or comment line is consumed whole
//! so a fence inside it is body text, the range end is never read, and the
//! caller receives the end of any leading space or tab run it can skip.

/// What the parser's `nl()` rule matches at a body position.
#[derive(Debug, PartialEq, Eq)]
pub(in super::super) enum NewlineMatch {
    /// The `nl()` token ends at the given offset.
    Matched(usize),
    /// The candidate comment or CRLF line continues beyond the search range.
    Truncated,
    /// No `nl()` matches at this position. The offset is the end of the leading
    /// run of spaces and tabs (just `start` when the byte there is not such a
    /// space), which cannot begin a fence or an `nl()` token, so the caller can
    /// resume there in one step.
    NoMatch(usize),
}

/// Match the parser's `nl()` rule at `start`, bounded by `limit`.
///
/// `nl()` is an optional comment line (leading spaces or tabs, `#`, then any
/// characters up to the line ending) together with `nl0()` (`\r?\n`), or
/// `nl0()` alone. A comment line is only recognized when `#` lies strictly
/// before `limit`; a comment whose `#` is at or past `limit` is outside the
/// range and is never inspected. `nl0()` fails on the spaces or tabs that
/// precede it, and the returned [`NewlineMatch::NoMatch`] offset lets the
/// caller skip the whole run without rescanning it at each position. A
/// comment line or CRLF cut by `limit` is reported as
/// [`NewlineMatch::Truncated`]. At the source end the parser's appended LF
/// completes a comment or a trailing CR without the scanner reading past the
/// range. An empty range (`start >= limit`) matches nothing and never reads
/// `source[start]`.
pub(in super::super) fn match_nl(source: &str, start: usize, limit: usize) -> NewlineMatch {
    if start >= limit {
        return NewlineMatch::NoMatch(start);
    }
    let bytes = source.as_bytes();
    let mut comment_start = start;
    while comment_start < limit && matches!(bytes.get(comment_start), Some(b' ' | b'\t')) {
        comment_start = comment_start.saturating_add(1);
    }
    if comment_start < limit && bytes.get(comment_start) == Some(&b'#') {
        return match_comment_line(bytes, comment_start.saturating_add(1), limit, source.len());
    }
    match match_nl0(bytes, start, limit, source.len()) {
        NewlineMatch::NoMatch(_) => NewlineMatch::NoMatch(comment_start),
        other => other,
    }
}

/// Match the rest of a comment line after its `#`, then its line ending.
///
/// A CRLF ending matches both bytes. A bare CR is ordinary comment text unless
/// it sits at the range end: at the source end the parser's appended LF
/// completes it, otherwise the range is truncated.
fn match_comment_line(bytes: &[u8], start: usize, limit: usize, source_len: usize) -> NewlineMatch {
    let mut cursor = start;
    loop {
        let Some(tail) = bytes.get(cursor..limit) else {
            return NewlineMatch::Truncated;
        };
        let Some(offset) = tail.iter().position(|byte| matches!(byte, b'\n' | b'\r')) else {
            return end_of_range(limit, source_len);
        };
        let at = cursor.saturating_add(offset);
        if bytes.get(at) == Some(&b'\n') {
            return NewlineMatch::Matched(at.saturating_add(1));
        }
        match cr_line_ending(bytes, at, limit, source_len) {
            Some(matched) => return matched,
            None => cursor = at.saturating_add(1),
        }
    }
}

/// Match a CRLF line ending at `cursor`, or report how a truncated CR ends.
///
/// Returns `None` when the CR is not paired with an LF inside the range so the
/// caller advances past it as an ordinary byte.
fn cr_line_ending(
    bytes: &[u8],
    cursor: usize,
    limit: usize,
    source_len: usize,
) -> Option<NewlineMatch> {
    let next = cursor.saturating_add(1);
    if next < limit {
        return (bytes.get(next) == Some(&b'\n'))
            .then(|| NewlineMatch::Matched(next.saturating_add(1)));
    }
    Some(if limit == source_len {
        NewlineMatch::Matched(limit)
    } else {
        NewlineMatch::Truncated
    })
}

/// The result at the range end: a match at the source end, else truncated.
const fn end_of_range(limit: usize, source_len: usize) -> NewlineMatch {
    if limit == source_len {
        NewlineMatch::Matched(limit)
    } else {
        NewlineMatch::Truncated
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
                    NewlineMatch::NoMatch(start)
                }
            } else if limit == source_len {
                NewlineMatch::Matched(limit)
            } else {
                NewlineMatch::Truncated
            }
        }
        _ => NewlineMatch::NoMatch(start),
    }
}
