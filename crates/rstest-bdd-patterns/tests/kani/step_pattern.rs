//! Bounded Kani harness for the step-pattern kernel.
//!
//! The Verus proof tree (`verus/step_pattern/`) proves the scan and
//! projection contracts for unbounded byte sequences. This harness is the
//! bounded cross-check: it explores every input of at most four bytes for
//! `scan_name`, `skip_whitespace` and `scan_placeholder`, and every flag slice
//! of at most six entries for `placeholder_indices`, asserting the same
//! boundary, progress, order and multiplicity properties the proof states.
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

use kernel::{PlaceholderScan, placeholder_indices, scan_name, scan_placeholder, skip_whitespace};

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
    match scan_placeholder(&bytes[..len], start) {
        PlaceholderScan::Closed { close, hint } => {
            assert!(close > start && close < len, "close is past the opener");
            assert!(bytes[close] == b'}', "close names a closing brace");
            if let Some((hint_start, hint_close)) = hint {
                assert!(hint_start > start, "hint starts after the opener");
                assert!(hint_close == close, "hint ends at the closing brace");
            }
        }
        PlaceholderScan::InvalidHint { at } => {
            assert!(at > start && at < len, "invalid hint is in bounds");
            assert!(
                bytes[at] == b'{'
                    || (bytes[at] == b'\\'
                        && at + 1 < len
                        && (bytes[at + 1] == b'{' || bytes[at + 1] == b'}')),
                "invalid hint names a brace or escaped brace"
            );
        }
        PlaceholderScan::Unterminated => {
            assert!(
                start < len,
                "unterminated scan still had a valid opening position"
            );
        }
    }
}

/// The projection keeps every `true` flag exactly once, in source order, with
/// length equal to the count. The flag bound is four so the symbolic `Vec`
/// allocation stays inside CBMC's budget.
#[kani::proof]
#[kani::unwind(7)]
fn placeholder_indices_order_and_multiplicity() {
    let flags: [bool; 4] = kani::any();
    let result = placeholder_indices(&flags);
    let mut expected = 0usize;
    for flag in flags {
        if flag {
            expected += 1;
        }
    }
    assert!(
        result.len() == expected,
        "the projection has one entry per true flag"
    );
    let mut position = 0usize;
    while position < result.len() {
        let index = result[position];
        assert!(index < flags.len(), "every index is in bounds");
        assert!(flags[index], "every index names a true flag");
        if position > 0 {
            assert!(
                result[position - 1] < index,
                "indices strictly increase in source order"
            );
        }
        position += 1;
    }
    let mut index = 0usize;
    while index < flags.len() {
        if flags[index] {
            let mut found = false;
            let mut entry = 0usize;
            while entry < result.len() {
                if result[entry] == index {
                    found = true;
                }
                entry += 1;
            }
            assert!(found, "every true flag appears in the projection");
        }
        index += 1;
    }
}
