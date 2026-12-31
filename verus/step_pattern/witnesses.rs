//! Non-vacuity witnesses for the placeholder scan and projection contracts.
//!
//! Each witness instantiates a contract on a concrete pattern and shows that
//! the result the kernel produces is one the contract permits.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};

use crate::kernel::{HintScan, PlaceholderScan};
use crate::spec::{balanced_contract, hint_contract, indices_contract, scan_contract};

verus! {

/// A plain `{x}` placeholder closes at its only closing brace.
pub proof fn witness_plain_placeholder() {
    let bytes = seq![b'{', b'x', b'}'];
    assert(scan_contract(bytes, 0, PlaceholderScan::Closed { close: 2usize, hint: None })) by (compute);
}

/// A typed `{n:u32}` placeholder records the hint span.
pub proof fn witness_typed_placeholder() {
    let bytes = seq![b'{', b'n', b':', b'u', b'3', b'2', b'}'];
    assert(scan_contract(
        bytes,
        0,
        PlaceholderScan::Closed { close: 6usize, hint: Some((3usize, 6usize)) },
    )) by (compute);
}

/// An empty name `{}` reports an invalid hint-free close.
pub proof fn witness_empty_name() {
    let bytes = seq![b'{', b'}'];
    assert(scan_contract(bytes, 0, PlaceholderScan::Closed { close: 1usize, hint: None })) by (compute);
}

/// An unterminated placeholder reports `Unterminated`.
pub proof fn witness_unterminated() {
    let bytes = seq![b'{', b'o', b'p', b'e', b'n'];
    assert(scan_contract(bytes, 0, PlaceholderScan::Unterminated)) by (compute);
}

/// A nested-brace body closes at the matching outer brace.
pub proof fn witness_nested_braces() {
    let bytes = seq![b'{', b'o', b' ', b'{', b'i', b'}', b'}'];
    assert(scan_contract(bytes, 0, PlaceholderScan::Closed { close: 6usize, hint: None })) by (compute);
}

/// A hint containing `{` is invalid at that brace.
pub proof fn witness_hint_brace() {
    let bytes = seq![b'{', b'n', b':', b'{', b'u', b'}', b'}'];
    assert(scan_contract(bytes, 0, PlaceholderScan::InvalidHint { at: 3usize })) by (compute);
}

/// A hint containing an escaped brace is invalid at the backslash.
pub proof fn witness_hint_escaped_brace() {
    let bytes = seq![b'{', b'n', b':', b'\\', b'{', b'}', b'}'];
    assert(scan_contract(bytes, 0, PlaceholderScan::InvalidHint { at: 3usize })) by (compute);
}



/// Two `true` flags project to both positions: duplicate placeholders are
/// kept, not collapsed.
pub proof fn witness_projection_keeps_duplicates() {
    let flags = seq![true, true];
    let result: Seq<usize> = seq![0usize, 1usize];
    assert(crate::spec::true_count(flags, 2) == 2) by (compute);
    assert forall|j: int| 0 <= j < result.len() implies
        ((result[j] as int) < (flags.len() as int) && flags[#[trigger] result[j] as int]) by {
        if j == 0 {
            assert(result[0] == 0usize);
        } else {
            assert(result[1] == 1usize);
        }
    }
    assert forall|j: int| 0 <= j && j + 1 < result.len() implies
        ((#[trigger] result[j] as int) < (result[j + 1] as int)) by {
        assert(result[0] == 0usize);
        assert(result[1] == 1usize);
    }
    assert forall|i: int| 0 <= i < flags.len() as int && flags[i] implies
        (exists|j: int| #![trigger result[j]] 0 <= j < result.len() && (result[j] as int) == i) by {
        if i == 0 {
            assert(result[0] == 0usize);
        } else {
            assert(result[1] == 1usize);
        }
    }
    assert(indices_contract(flags, result));
}

/// A hint that ends at `}` cannot be reported as unterminated, and a hint
/// that starts with `{` cannot be reported as closed past it.
pub proof fn witness_hint_terminators() {
    let typed = seq![b'{', b'n', b':', b'u', b'}'];
    assert(!hint_contract(typed, 2, HintScan::Unterminated));
    assert(hint_contract(typed, 2, HintScan::Closed { start: 3usize, close: 4usize })) by (compute);
    let braced = seq![b'{', b'n', b':', b'{', b'u', b'}', b'}'];
    assert(!hint_contract(braced, 2, HintScan::Closed { start: 3usize, close: 6usize }));
    assert(hint_contract(braced, 2, HintScan::Invalid { at: 3usize })) by (compute);
}

/// Equal distinct-name sets with different multiplicities differ in count:
/// one placeholder versus two occurrences of the same name.
pub proof fn witness_projection_multiplicity() {
    let once = seq![true, false];
    let twice = seq![true, true];
    assert(crate::spec::true_count(once, 2) == 1) by (compute);
    assert(crate::spec::true_count(twice, 2) == 2) by (compute);
}

}
