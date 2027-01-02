//! Bounded Kani harness for the step-pattern kernel.
//!
//! The Verus proof tree (`verus/step_pattern/`) proves the scan and
//! projection contracts for unbounded sequences. This harness is the
//! bounded cross-check: it explores every input of at most four bytes for
//! `scan_name`, `skip_whitespace` and `scan_placeholder`, the literal versus
//! placeholder token choice and a repeated-name token pair for
//! `project_occurrences`, asserting the same boundary, progress, order and
//! multiplicity properties the proof states. Concrete names and a two-token
//! bound keep the `String`/`Vec` heap inside CBMC's memory budget.
//!
//! Run from the repository root with:
//!
//! ```text
//! kani crates/rstest-bdd-patterns/tests/kani/step_pattern.rs
//! ```
//!
//! The harness is not a required gate; `make verus*` remains the unbounded
//! proof, and `cargo test` does not discover files in a subdirectory.

#[path = "../../src/pattern/kernel.rs"]
mod kernel;

use kernel::{
    PlaceholderScan, Token, project_occurrences, scan_name, scan_placeholder, skip_whitespace,
};

/// A bounded byte buffer and a valid length into it.
fn bounded_bytes<const N: usize>() -> ([u8; N], usize) {
    let bytes: [u8; N] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= N);
    (bytes, len)
}

/// A name run advances past `start` by at least one byte and stops on a
/// non-name byte or the end of input.
#[kani::proof]
#[kani::unwind(9)]
fn scan_name_progress_and_boundary() {
    let (bytes, len) = bounded_bytes::<4>();
    let start: usize = kani::any();
    kani::assume(start < len);
    let end = scan_name(&bytes[..len], start);
    assert!(end > start, "the name run advances past the opening brace");
    assert!(end <= len, "the name run stays in bounds");
    for index in start + 1..end {
        let byte = bytes[index];
        assert!(
            byte.is_ascii_alphanumeric() || byte == b'_',
            "every stepped byte is a name byte"
        );
    }
    if end < len {
        let byte = bytes[end];
        assert!(
            !(byte.is_ascii_alphanumeric() || byte == b'_'),
            "the run stops at the first non-name byte"
        );
    }
}

/// The whitespace run advances monotonically and stops on a non-whitespace
/// byte or the end of input.
#[kani::proof]
#[kani::unwind(9)]
fn skip_whitespace_progress_and_boundary() {
    let (bytes, len) = bounded_bytes::<4>();
    let index: usize = kani::any();
    kani::assume(index <= len);
    let end = skip_whitespace(&bytes[..len], index);
    assert!(end >= index, "whitespace scanning never moves backwards");
    assert!(end <= len, "whitespace scanning stays in bounds");
    for cursor in index..end {
        assert!(
            bytes[cursor].is_ascii_whitespace(),
            "every stepped byte is ASCII whitespace"
        );
    }
    if end < len {
        assert!(
            !bytes[end].is_ascii_whitespace(),
            "the run stops at the first non-whitespace byte"
        );
    }
}

/// A placeholder scan starting at an opening brace reports a valid boundary:
/// a closed result names an in-bounds `}` strictly after `start`, an invalid
/// hint names an in-bounds offending byte strictly after `start`, and an
/// unterminated result leaves the input without a matching close.
#[kani::proof]
#[kani::unwind(9)]
fn scan_placeholder_boundaries() {
    let (bytes, len) = bounded_bytes::<4>();
    let start: usize = kani::any();
    kani::assume(start < len);
    kani::assume(bytes[start] == b'{');
    check_placeholder_result(&bytes[..len], start, scan_placeholder(&bytes[..len], start));
}

/// Assert the boundary contract for one scan result at `start`.
fn check_placeholder_result(bytes: &[u8], start: usize, result: PlaceholderScan) {
    match result {
        PlaceholderScan::Closed { close, hint } => {
            assert_close_result(bytes, start, close, hint);
        }
        PlaceholderScan::InvalidHint { at } => {
            assert_invalid_hint(bytes, start, at);
        }
        PlaceholderScan::Unterminated => {
            assert!(
                reference_unterminated(bytes, start),
                "unterminated requires an independent scan to agree"
            );
        }
    }
}

/// A closed result names a later in-bounds `}` and agrees on any hint span.
fn assert_close_result(bytes: &[u8], start: usize, close: usize, hint: Option<(usize, usize)>) {
    assert!(
        close > start && close < bytes.len(),
        "close is past the opener"
    );
    assert!(bytes[close] == b'}', "close names a closing brace");
    if let Some((hint_start, hint_close)) = hint {
        assert!(hint_start > start, "hint starts after the opener");
        assert!(hint_close == close, "hint ends at the closing brace");
    }
}

/// An invalid hint names an in-bounds brace or escaped brace.
fn assert_invalid_hint(bytes: &[u8], start: usize, at: usize) {
    assert!(at > start && at < bytes.len(), "invalid hint is in bounds");
    let is_brace = bytes[at] == b'{';
    let is_escaped =
        bytes[at] == b'\\' && at + 1 < bytes.len() && matches!(bytes[at + 1], b'{' | b'}');
    assert!(
        is_brace || is_escaped,
        "invalid hint names a brace or escaped brace"
    );
}

/// Independent linear scan for a closing terminator at or after `start`.
///
/// This does not share code with the production kernel: a placeholder is
/// unterminated only when no `}` closes it, either as the first `}` of a
/// hint or as the zero-balance `}` of a nested body.
fn reference_unterminated(bytes: &[u8], start: usize) -> bool {
    let mut depth = 0usize;
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'}' if depth == 0 => return false,
            b'}' => depth -= 1,
            b'{' => depth += 1,
            _ => {}
        }
        index += 1;
    }
    true
}

/// A closed control: `{x}` must not be reported unterminated.
#[kani::proof]
fn closed_placeholder_is_not_unterminated() {
    let bytes = [b'{', b'x', b'}'];
    let result = scan_placeholder(&bytes, 0);
    assert!(
        matches!(result, PlaceholderScan::Closed { close: 2, .. }),
        "a closed placeholder reports its closing brace"
    );
}

/// One symbolic choice: a literal token or a placeholder token with fixed
/// name and span. Concrete names keep CBMC's symbolic heap within budget.
fn sample_token(is_placeholder: bool, at: usize) -> Token {
    if is_placeholder {
        Token::Placeholder {
            start: at,
            end: at + 1,
            name: String::from("a"),
            hint: None,
        }
    } else {
        Token::Literal(String::from("x"))
    }
}

/// The projection keeps one occurrence for a placeholder token and none for a
/// literal, preserving the name and span.
#[kani::proof]
#[kani::unwind(6)]
fn project_occurrences_keeps_placeholder_and_drops_literal() {
    let is_placeholder: bool = kani::any();
    let tokens = vec![sample_token(is_placeholder, 3)];
    let (occurrences, distinct) = project_occurrences(&tokens);
    if is_placeholder {
        assert_eq!(occurrences.len(), 1, "one placeholder yields one occurrence");
        assert_eq!(occurrences[0].name, "a", "the name is preserved");
        assert_eq!(occurrences[0].start, 3, "the start is preserved");
        assert_eq!(occurrences[0].end, 4, "the end is preserved");
        assert_eq!(distinct.len(), 1, "the name is recorded once");
        assert_eq!(distinct[0], "a", "the recorded name is preserved");
    } else {
        assert!(occurrences.is_empty(), "a literal yields no occurrence");
        assert!(distinct.is_empty(), "a literal records no name");
    }
}

/// The projection keeps every occurrence of a repeated name in source order
/// while recording the distinct name once at its first occurrence.
#[kani::proof]
#[kani::unwind(8)]
fn project_occurrences_preserves_repeated_names() {
    let tokens = vec![
        Token::Placeholder {
            start: 0,
            end: 3,
            name: String::from("a"),
            hint: None,
        },
        Token::Placeholder {
            start: 8,
            end: 11,
            name: String::from("a"),
            hint: None,
        },
    ];
    let (occurrences, distinct) = project_occurrences(&tokens);
    assert_eq!(occurrences.len(), 2, "both repeated occurrences survive");
    assert_eq!(occurrences[0].start, 0, "first occurrence keeps its span");
    assert_eq!(occurrences[1].start, 8, "second occurrence keeps its span");
    assert_eq!(occurrences[0].end, 3, "first occurrence keeps its end");
    assert_eq!(occurrences[1].end, 11, "second occurrence keeps its end");
    assert_eq!(distinct.len(), 1, "the repeated name is recorded once");
    assert_eq!(distinct[0], "a", "the distinct name is preserved");
}
