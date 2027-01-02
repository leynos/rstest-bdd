//! Non-vacuity witnesses for the placeholder scan and projection contracts.
//!
//! Each witness instantiates a contract on a concrete pattern and asserts the
//! contract's spec on concrete values, showing the contract is satisfiable.
//! The witnesses do not execute the kernel; the kernel is verified against
//! these contracts in `verified.rs` and `verified_projection.rs`.

use vstd::prelude::{int, arbitrary, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};

use crate::kernel::{HintScan, PlaceholderOccurrence, PlaceholderScan, Token};
use crate::spec::{balanced_contract, hint_contract, projection_contract, is_name_byte, is_whitespace, scan_contract};

verus! {

/// A plain `{x}` placeholder closes at its only closing brace.
pub proof fn witness_plain_placeholder() {
    let bytes = seq![b'{', b'x', b'}'];
    assert(is_name_byte(bytes[1]));
    assert(!is_name_byte(bytes[2]));
    assert(crate::spec::name_run(bytes, 1) == 2) by { reveal_with_fuel(crate::spec::name_run, 3); };
    assert(!is_whitespace(bytes[2]));
    assert(crate::spec::ws_run(bytes, 2) == 2);
    assert(crate::spec::names_present(bytes, 1, 2)) by { reveal_with_fuel(crate::spec::names_present, 3); };
    assert(crate::spec::braces_absent(bytes, 0, 2)) by { reveal_with_fuel(crate::spec::braces_absent, 4); };
    assert(crate::spec::scan_name_contract(bytes, 0, 2));
    assert(crate::spec::skip_whitespace_contract(bytes, 2, 2));
    assert(crate::spec::balanced_closed_at(bytes, 2, 2)) by {
        reveal_with_fuel(crate::spec::balance, 2);
        assert(crate::spec::balance_nonnegative(bytes, 2, 2)) by {
            assert forall|k: int| 2 <= k <= 2 implies crate::spec::balance(bytes, 2, k) >= 0 by {
                assert(k == 2);
            }
        }
        assert(crate::spec::no_early_close(bytes, 2, 2));
    }
    assert(scan_contract(bytes, 0, PlaceholderScan::Closed { close: 2usize, hint: None }));
}

/// A typed `{n:u32}` placeholder records the hint span.
pub proof fn witness_typed_placeholder() {
    let bytes = seq![b'{', b'n', b':', b'u', b'3', b'2', b'}'];
    assert(is_name_byte(bytes[1]));
    assert(!is_name_byte(bytes[2]));
    assert(crate::spec::name_run(bytes, 1) == 2) by { reveal_with_fuel(crate::spec::name_run, 3); };
    assert(!is_whitespace(bytes[2]));
    assert(crate::spec::ws_run(bytes, 2) == 2);
    assert(crate::spec::names_present(bytes, 1, 2)) by { reveal_with_fuel(crate::spec::names_present, 3); };
    assert(crate::spec::braces_absent(bytes, 0, 2)) by { reveal_with_fuel(crate::spec::braces_absent, 4); };
    assert(crate::spec::scan_name_contract(bytes, 0, 2));
    assert(crate::spec::skip_whitespace_contract(bytes, 2, 2));
    assert(crate::spec::hint_closes_at(bytes, 3, 3, 6)) by { reveal_with_fuel(crate::spec::hint_prefix_clean, 5); };
    assert(scan_contract(
        bytes,
        0,
        PlaceholderScan::Closed { close: 6usize, hint: Some((3usize, 6usize)) },
    ));
}

/// An empty name `{}` reports an invalid hint-free close.
pub proof fn witness_empty_name() {
    let bytes = seq![b'{', b'}'];
    assert(!is_name_byte(bytes[1]));
    assert(crate::spec::name_run(bytes, 1) == 1);
    assert(!is_whitespace(bytes[1]));
    assert(crate::spec::ws_run(bytes, 1) == 1);
    assert(crate::spec::names_present(bytes, 1, 1));
    assert(crate::spec::braces_absent(bytes, 0, 1)) by { reveal_with_fuel(crate::spec::braces_absent, 2); };
    assert(crate::spec::scan_name_contract(bytes, 0, 1));
    assert(crate::spec::skip_whitespace_contract(bytes, 1, 1));
    assert(crate::spec::balanced_closed_at(bytes, 1, 1)) by {
        reveal_with_fuel(crate::spec::balance, 2);
        assert(crate::spec::balance_nonnegative(bytes, 1, 1)) by {
            assert forall|k: int| 1 <= k <= 1 implies crate::spec::balance(bytes, 1, k) >= 0 by {
                assert(k == 1);
            }
        }
        assert(crate::spec::no_early_close(bytes, 1, 1));
    }
    assert(scan_contract(bytes, 0, PlaceholderScan::Closed { close: 1usize, hint: None }));
}

/// An unterminated placeholder reports `Unterminated`.
pub proof fn witness_unterminated() {
    let bytes = seq![b'{', b'o', b'p', b'e', b'n'];
    assert(crate::spec::name_run(bytes, 1) == 5) by { reveal_with_fuel(crate::spec::name_run, 6); };
    assert(crate::spec::ws_run(bytes, 5) == 5);
    assert(crate::spec::names_present(bytes, 1, 5)) by { reveal_with_fuel(crate::spec::names_present, 6); };
    assert(crate::spec::braces_absent(bytes, 0, 5)) by { reveal_with_fuel(crate::spec::braces_absent, 7); };
    assert(crate::spec::scan_name_contract(bytes, 0, 5));
    assert(crate::spec::skip_whitespace_contract(bytes, 5, 5));
    assert(crate::spec::balanced_unterminated(bytes, 5)) by {
        assert(crate::spec::balance_nonnegative(bytes, 5, 5));
        assert(crate::spec::no_early_close(bytes, 5, 5));
    }
    assert(scan_contract(bytes, 0, PlaceholderScan::Unterminated));
}

/// A nested-brace body closes at the matching outer brace.
pub proof fn witness_nested_braces() {
    let bytes = seq![b'{', b'o', b' ', b'{', b'i', b'}', b'}'];
    assert(crate::spec::name_run(bytes, 1) == 2) by { reveal_with_fuel(crate::spec::name_run, 3); };
    assert(crate::spec::ws_run(bytes, 2) == 3) by { reveal_with_fuel(crate::spec::ws_run, 3); };
    assert(crate::spec::names_present(bytes, 1, 2)) by { reveal_with_fuel(crate::spec::names_present, 3); };
    assert(crate::spec::braces_absent(bytes, 0, 2)) by { reveal_with_fuel(crate::spec::braces_absent, 4); };
    assert(crate::spec::scan_name_contract(bytes, 0, 2));
    assert(crate::spec::skip_whitespace_contract(bytes, 2, 3));
    assert(crate::spec::balanced_closed_at(bytes, 3, 6)) by {
        reveal_with_fuel(crate::spec::balance, 5);
        assert(crate::spec::balance(bytes, 3, 6) == 0);
        assert(crate::spec::balance_nonnegative(bytes, 3, 6)) by {
            assert forall|k: int| 3 <= k <= 6 implies crate::spec::balance(bytes, 3, k) >= 0 by {
                assert(k == 3 || k == 4 || k == 5 || k == 6);
            }
        }
        assert(crate::spec::no_early_close(bytes, 3, 6));
    }
    assert(scan_contract(bytes, 0, PlaceholderScan::Closed { close: 6usize, hint: None }));
}

/// A hint containing `{` is invalid at that brace.
pub proof fn witness_hint_brace() {
    let bytes = seq![b'{', b'n', b':', b'{', b'u', b'}', b'}'];
    assert(crate::spec::name_run(bytes, 1) == 2) by { reveal_with_fuel(crate::spec::name_run, 3); };
    assert(crate::spec::ws_run(bytes, 2) == 2);
    assert(crate::spec::names_present(bytes, 1, 2)) by { reveal_with_fuel(crate::spec::names_present, 3); };
    assert(crate::spec::braces_absent(bytes, 0, 2)) by { reveal_with_fuel(crate::spec::braces_absent, 4); };
    assert(crate::spec::scan_name_contract(bytes, 0, 2));
    assert(crate::spec::skip_whitespace_contract(bytes, 2, 2));
    assert(crate::spec::hint_invalid_first(bytes, 3, 3)) by { reveal_with_fuel(crate::spec::hint_prefix_clean, 2); };
    assert(scan_contract(bytes, 0, PlaceholderScan::InvalidHint { at: 3usize }));
}

/// A hint containing an escaped brace is invalid at the backslash.
pub proof fn witness_hint_escaped_brace() {
    let bytes = seq![b'{', b'n', b':', b'\\', b'{', b'}', b'}'];
    assert(crate::spec::name_run(bytes, 1) == 2) by { reveal_with_fuel(crate::spec::name_run, 3); };
    assert(crate::spec::ws_run(bytes, 2) == 2);
    assert(crate::spec::names_present(bytes, 1, 2)) by { reveal_with_fuel(crate::spec::names_present, 3); };
    assert(crate::spec::braces_absent(bytes, 0, 2)) by { reveal_with_fuel(crate::spec::braces_absent, 4); };
    assert(crate::spec::scan_name_contract(bytes, 0, 2));
    assert(crate::spec::skip_whitespace_contract(bytes, 2, 2));
    assert(crate::spec::hint_invalid_first(bytes, 3, 3)) by { reveal_with_fuel(crate::spec::hint_prefix_clean, 2); };
    assert(scan_contract(bytes, 0, PlaceholderScan::InvalidHint { at: 3usize }));
}

/// The projection contract is satisfiable: one placeholder token projects to
/// one occurrence and one distinct name, with the same name, hint and span.
pub proof fn witness_projection_contract() {
    let name: String = arbitrary();
    let token = Token::Placeholder {
        start: 0usize,
        end: 7usize,
        name,
        hint: None,
    };
    let occurrence = PlaceholderOccurrence {
        name,
        hint: None,
        start: 0usize,
        end: 7usize,
    };
    let distinct = seq![name];
    assert(projection_contract(
        seq![token],
        seq![occurrence],
        distinct,
    )) by {
        reveal_with_fuel(crate::projection_spec::occ_views_upto, 2);
        reveal_with_fuel(crate::projection_spec::distinct_upto, 2);
    };
}

/// A hint that ends at `}` cannot be reported as unterminated, and a hint
/// that starts with `{` cannot be reported as closed past it.
pub proof fn witness_hint_terminators() {
    let typed = seq![b'{', b'n', b':', b'u', b'}'];
    assert(!hint_contract(typed, 2, HintScan::Unterminated));
    assert(hint_contract(typed, 2, HintScan::Closed { start: 3usize, close: 4usize })) by { reveal_with_fuel(crate::spec::hint_prefix_clean, 3); };
    let braced = seq![b'{', b'n', b':', b'{', b'u', b'}', b'}'];
    assert(!hint_contract(braced, 2, HintScan::Closed { start: 3usize, close: 6usize }));
    assert(hint_contract(braced, 2, HintScan::Invalid { at: 3usize })) by { reveal_with_fuel(crate::spec::hint_prefix_clean, 3); };
}

}
