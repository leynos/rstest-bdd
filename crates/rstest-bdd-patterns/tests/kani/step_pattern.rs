//! Bounded Kani harness for the step-pattern kernel.
//!
//! The Verus proof tree (`verus/step_pattern/`) proves the scan and
//! projection contracts for unbounded byte sequences. This harness is the
//! bounded cross-check: it explores every input of at most four bytes for
//! `scan_name`, `skip_whitespace` and `scan_placeholder`, and every flag slice
//! of at most four entries for `placeholder_indices`, asserting the same
//! boundary, progress, order and multiplicity properties the proof states.
//! The flag bound is four rather than six so the symbolic `Vec` allocation
//! stays inside CBMC's budget.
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

/// The projection keeps every `true` flag exactly once, in source order, with
/// length equal to the count. The flag bound is four so the symbolic `Vec`
/// allocation stays inside CBMC's budget.
#[kani::proof]
#[kani::unwind(7)]
fn placeholder_indices_order_and_multiplicity() {
    let flags: [bool; 4] = kani::any();
    let result = placeholder_indices(&flags);
    assert_eq!(
        result.len(),
        true_flag_count(&flags),
        "the projection has one entry per true flag"
    );
    assert_indices_ordered(&flags, &result);
    for index in 0..flags.len() {
        if flags[index] {
            assert!(result.contains(&index), "every true flag appears once");
        }
    }
}

/// Count the true flags in a slice.
fn true_flag_count(flags: &[bool]) -> usize { flags.iter().filter(|&&flag| flag).count() }

/// Every projected index is in bounds, names a true flag, and strictly
/// increases in source order.
fn assert_indices_ordered(flags: &[bool], result: &[usize]) {
    let mut previous: Option<usize> = None;
    for &index in result {
        assert!(index < flags.len(), "every index is in bounds");
        assert!(flags[index], "every index names a true flag");
        if let Some(before) = previous {
            assert!(before < index, "indices strictly increase in source order");
        }
        previous = Some(index);
    }
}
