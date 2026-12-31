//! Pure byte scans for step-pattern lexing.
//!
//! This module is the production owner of the "where does this placeholder
//! end" decision and of the placeholder-order projection. The lexer delegates
//! every `{name...}` placeholder to [`scan_placeholder`], and
//! [`placeholder_indices`] selects placeholder tokens in source order for the
//! compiled projection. The proof root `verus/step_pattern/main.rs` imports
//! this file with `#[path]`, so the functions proved there are the functions
//! `rstest-bdd-patterns` ships.
//!
//! The scan starts at a placeholder's opening `{`, skips the ASCII name run and
//! an optional whitespace run, and then either scans a `:hint` to its closing
//! `}` or finds the matching `}` with a balanced-brace scan over a body that
//! may contain nested `{...}`. It never reads past `bytes.len()`, and every
//! reported `close` satisfies `start < close < bytes.len()`.
//!
//! # Verification bridge
//!
//! Verus builds (`cfg(verus_keep_ghost)`) compile the `verified` module, which
//! carries the same executable logic with `requires`/`ensures` clauses and
//! loop invariants; ordinary builds compile the shipped definitions above it.
//! Specifications and proof blocks are gated on `cfg(verus_keep_ghost)`, which
//! the ordinary toolchain erases. The crate's `unexpected_cfgs` configuration
//! names that cfg so the build stays warning-free. The specification functions
//! live in the proof tree, not in this crate, which is why they appear only
//! inside the gated code.

/// Byte value of an opening brace.
#[cfg(not(verus_keep_ghost))]
const OPEN_BRACE: u8 = b'{';
/// Byte value of a closing brace.
#[cfg(not(verus_keep_ghost))]
const CLOSE_BRACE: u8 = b'}';
/// Byte value separating a placeholder name from its type hint.
#[cfg(not(verus_keep_ghost))]
const COLON: u8 = b':';
/// Byte value of an ASCII backslash.
#[cfg(not(verus_keep_ghost))]
const BACKSLASH: u8 = b'\\';

/// Outcome of locating one placeholder's end.
///
/// The caller distinguishes a well-formed placeholder from a malformed hint
/// (nested brace or escaped brace) and a missing closing brace, so error
/// reporting stays in the caller while the boundary decision stays here.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceholderScan {
    /// The placeholder closed at `close` (the offset of its `}`). `hint` is
    /// the byte range of the hint text between the colon and `close`, present
    /// when the placeholder wrote `:hint`.
    Closed {
        /// Byte offset of the closing `}`.
        close: usize,
        /// Byte range of the hint text, when the placeholder has one.
        hint: Option<(usize, usize)>,
    },
    /// No closing brace was found before the end of the input.
    Unterminated,
    /// A `{` or an escaped brace appeared inside the hint. `at` is the byte
    /// offset of the offending byte, or of the backslash for an escape.
    InvalidHint {
        /// Byte offset of the offending byte.
        at: usize,
    },
}

/// How a colon-led hint scan ended.
#[cfg(not(verus_keep_ghost))]
enum HintScan {
    /// The hint text runs from the first field to the closing brace offset.
    Closed {
        /// First byte of the hint text.
        start: usize,
        /// Offset of the closing `}`.
        close: usize,
    },
    /// A `{` or an escaped brace appeared in the hint.
    Invalid {
        /// Offset of the offending byte.
        at: usize,
    },
    /// The input ended before a closing `}`.
    Unterminated,
}

/// Return whether `byte` may continue a placeholder name.
#[cfg(not(verus_keep_ghost))]
// vstd gives no specification to the `is_ascii_*` helpers Clippy suggests, so
// the explicit ranges are kept and mirrored statement for statement in the
// Verus twin.
#[expect(
    clippy::manual_is_ascii_check,
    reason = "explicit ranges mirror the Verus twin, which vstd cannot check"
)]
fn is_name_byte(byte: u8) -> bool {
    (b'A'..=b'Z').contains(&byte)
        || (b'a'..=b'z').contains(&byte)
        || (b'0'..=b'9').contains(&byte)
        || byte == b'_'
}

/// Return whether `byte` is ASCII whitespace.
#[cfg(not(verus_keep_ghost))]
fn is_ascii_whitespace(byte: u8) -> bool {
    byte == b' ' || byte == b'\t' || byte == b'\n' || byte == 0x0c || byte == b'\r'
}

/// Advance past the name run that starts after `start`.
///
/// `start` is a placeholder's opening brace offset. The scan begins at
/// `start + 1` and stops at the first byte that is not an ASCII alphanumeric
/// or underscore, or at `bytes.len()` when the run reaches the end.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn scan_name(bytes: &[u8], start: usize) -> usize {
    let mut index = start.saturating_add(1);
    while index < bytes.len() && is_name_byte(bytes.get(index).copied().unwrap_or_default()) {
        index += 1;
    }
    index
}

/// Skip ASCII whitespace at or after `index`.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn skip_whitespace(bytes: &[u8], index: usize) -> usize {
    let mut cursor = index;
    while cursor < bytes.len()
        && is_ascii_whitespace(bytes.get(cursor).copied().unwrap_or_default())
    {
        cursor += 1;
    }
    cursor
}

/// Scan a colon-led hint that starts just after `colon`.
#[cfg(not(verus_keep_ghost))]
fn scan_hint(bytes: &[u8], colon: usize) -> HintScan {
    let hint_start = colon.saturating_add(1);
    let mut cursor = hint_start;
    while cursor < bytes.len() {
        let byte = bytes.get(cursor).copied().unwrap_or_default();
        if byte == CLOSE_BRACE {
            return HintScan::Closed {
                start: hint_start,
                close: cursor,
            };
        }
        if byte == OPEN_BRACE {
            return HintScan::Invalid { at: cursor };
        }
        if byte == BACKSLASH
            && matches!(
                bytes.get(cursor.saturating_add(1)),
                Some(&OPEN_BRACE | &CLOSE_BRACE)
            )
        {
            return HintScan::Invalid { at: cursor };
        }
        cursor += 1;
    }
    HintScan::Unterminated
}

/// Find the hint-free body's closing brace, balancing nested `{` and `}`.
#[cfg(not(verus_keep_ghost))]
fn scan_balanced_body(bytes: &[u8], start: usize) -> PlaceholderScan {
    let mut cursor = start;
    let mut depth: usize = 0;
    while cursor < bytes.len() {
        let byte = bytes.get(cursor).copied().unwrap_or_default();
        match byte {
            OPEN_BRACE => {
                depth = depth.saturating_add(1);
            }
            CLOSE_BRACE if depth == 0 => {
                return PlaceholderScan::Closed {
                    close: cursor,
                    hint: None,
                };
            }
            CLOSE_BRACE => {
                depth = depth.saturating_sub(1);
            }
            _ => {
                // Any other byte leaves the brace depth unchanged.
            }
        }
        cursor += 1;
    }
    PlaceholderScan::Unterminated
}

/// Locate the closing brace of one placeholder, starting at its opening brace.
///
/// `start` must be the offset of a `{`. The returned `close` is the offset of
/// the matching `}`, always `start < close < bytes.len()`. Without a hint the
/// body may contain nested braces, matched by balancing.
#[cfg(not(verus_keep_ghost))]
pub fn scan_placeholder(bytes: &[u8], start: usize) -> PlaceholderScan {
    // `start` is the opening brace's offset; the scan starts after it.
    let name_end = scan_name(bytes, start);
    let after_whitespace = skip_whitespace(bytes, name_end);
    if bytes.get(after_whitespace) != Some(&COLON) {
        let result = scan_balanced_body(bytes, after_whitespace);
        return result;
    }
    let result = scan_hint(bytes, after_whitespace);
    match result {
        HintScan::Closed {
            start: hint_start,
            close,
        } => PlaceholderScan::Closed {
            close,
            hint: Some((hint_start, close)),
        },
        HintScan::Invalid { at } => PlaceholderScan::InvalidHint { at },
        HintScan::Unterminated => PlaceholderScan::Unterminated,
    }
}

/// Return the offsets of every `true` flag, in ascending order.
///
/// The projection uses this to keep placeholder occurrences in source order
/// and with their full multiplicity: duplicate names at different offsets are
/// distinct entries, and no `true` position is dropped.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn placeholder_indices(flags: &[bool]) -> Vec<usize> {
    let mut indices: Vec<usize> = Vec::new();
    let mut index: usize = 0;
    while index < flags.len() {
        if flags.get(index).copied().unwrap_or_default() {
            indices.push(index);
        }
        index += 1;
    }
    indices
}

#[cfg(verus_keep_ghost)]
#[path = "kernel/verified.rs"]
mod verified;
#[cfg(verus_keep_ghost)]
#[path = "kernel/verified_projection.rs"]
mod verified_projection;
#[cfg(verus_keep_ghost)]
pub use verified::{
    HintScan,
    PlaceholderScan,
    placeholder_indices,
    scan_name,
    scan_placeholder,
    skip_whitespace,
};
