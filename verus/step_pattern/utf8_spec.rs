//! UTF-8 boundary facts for the step-pattern scan offsets.
//!
//! The production lexer obtains placeholder and brace offsets from
//! `str::char_indices` (which vstd does not model), and the kernel scans bytes
//! without knowing about encoding. These lemmas connect the two: in valid
//! UTF-8, every offset the scan reports points at an ASCII delimiter or its
//! successor, both of which are character boundaries. The lexer's own
//! `char_indices` iteration and token contiguity are covered by proptest
//! assertions; the proof cannot model that iterator directly.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::utf8::*;

use crate::kernel::PlaceholderScan;
use crate::spec::{name_run, scan_contract, ws_run};

verus! {

/// An ASCII byte is a one-byte scalar and therefore a leading byte.
proof fn lemma_ascii_width1(byte: u8)
    requires byte < 0x80,
    ensures is_leading_byte_width_1(byte),
{
}

/// Leading bytes are not continuation bytes.
proof fn lemma_not_cont_leading(byte: u8)
    requires
        is_leading_byte_width_1(byte) || is_leading_byte_width_2(byte)
            || is_leading_byte_width_3(byte) || is_leading_byte_width_4(byte),
    ensures !is_continuation_byte(byte),
{
}

/// The bytes after the first scalar of valid UTF-8 are continuation bytes.
proof fn lemma_first_scalar_tail_cont(bytes: Seq<u8>)
    requires
        valid_utf8(bytes),
        bytes.len() > 0,
    ensures
        length_of_first_scalar(bytes) >= 1,
        length_of_first_scalar(bytes) <= bytes.len() as int,
        forall|k: int| 1 <= k < length_of_first_scalar(bytes) ==> is_continuation_byte(
            #[trigger] bytes[k],
        ),
        forall|k: int| 0 <= k < length_of_first_scalar(bytes) ==> bytes[k] >= 0x80 || k == 0,
{
    reveal_with_fuel(valid_utf8, 2);
    assert(valid_first_scalar(bytes));
    assert(valid_leading_and_continuation_bytes_first_codepoint(bytes));
    assert(length_of_first_scalar(bytes) == length_of_first_codepoint(bytes));
    if is_leading_byte_width_1(bytes[0]) {
        assert(length_of_first_scalar(bytes) == 1);
    } else if is_leading_byte_width_2(bytes[0]) {
        assert(length_of_first_scalar(bytes) == 2);
        assert(bytes.len() >= 2);
        assert(is_continuation_byte(bytes[1]));
    } else if is_leading_byte_width_3(bytes[0]) {
        assert(length_of_first_scalar(bytes) == 3);
        assert(bytes.len() >= 3);
        assert(is_continuation_byte(bytes[1]) && is_continuation_byte(bytes[2]));
    } else {
        assert(is_leading_byte_width_4(bytes[0]));
        assert(length_of_first_scalar(bytes) == 4);
        assert(bytes.len() >= 4);
        assert(
            is_continuation_byte(bytes[1]) && is_continuation_byte(bytes[2])
                && is_continuation_byte(bytes[3])
        );
    }
}

/// An ASCII byte inside valid UTF-8 is followed by a non-continuation byte.
proof fn lemma_ascii_next_not_cont(bytes: Seq<u8>, i: int)
    requires
        valid_utf8(bytes),
        0 <= i,
        i + 1 < bytes.len() as int,
        bytes[i] < 0x80,
    ensures !is_continuation_byte(bytes[i + 1]),
    decreases bytes.len(),
{
    if i == 0 {
        reveal_with_fuel(valid_utf8, 2);
        assert(valid_first_scalar(bytes));
        assert(valid_leading_and_continuation_bytes_first_codepoint(bytes));
        assert(is_leading_byte_width_1(bytes[0]));
        assert(
            !is_leading_byte_width_2(bytes[0]) && !is_leading_byte_width_3(bytes[0])
                && !is_leading_byte_width_4(bytes[0])
        );
        assert(length_of_first_scalar(bytes) == 1);
        assert(pop_first_scalar(bytes) == bytes.subrange(1, bytes.len() as int));
        assert(valid_utf8(pop_first_scalar(bytes)));
        assert(pop_first_scalar(bytes).len() > 0);
        reveal_with_fuel(valid_utf8, 2);
        assert(valid_first_scalar(pop_first_scalar(bytes)));
        assert(valid_leading_and_continuation_bytes_first_codepoint(pop_first_scalar(bytes)));
        let tail = pop_first_scalar(bytes);
        assert(tail[0] == bytes[1]);
        assert(
            is_leading_byte_width_1(tail[0]) || is_leading_byte_width_2(tail[0])
                || is_leading_byte_width_3(tail[0]) || is_leading_byte_width_4(tail[0])
        );
        assert(!is_continuation_byte(tail[0]));
    } else {
        reveal_with_fuel(valid_utf8, 2);
        lemma_first_scalar_tail_cont(bytes);
        let l = length_of_first_scalar(bytes);
        assert(l >= 1 && l <= bytes.len() as int);
        assert(!(1 <= i < l));
        assert(i >= l);
        let tail = pop_first_scalar(bytes);
        assert(tail =~= bytes.subrange(l, bytes.len() as int));
        assert(tail[i - l] == bytes[i]);
        assert(i - l >= 0 && i - l + 1 < tail.len() as int);
        lemma_ascii_next_not_cont(tail, i - l);
        assert(tail[i - l + 1] == bytes[i + 1]);
    }
}

/// An ASCII byte is a character boundary, and so is its successor.
proof fn lemma_ascii_successor_boundary(bytes: Seq<u8>, i: int)
    requires
        valid_utf8(bytes),
        0 <= i < bytes.len() as int,
        bytes[i] < 0x80,
    ensures
        is_char_boundary(bytes, i),
        is_char_boundary(bytes, i + 1),
{
    is_char_boundary_iff_not_is_continuation_byte(bytes, i);
    assert(!is_continuation_byte(bytes[i]));
    if i + 1 < bytes.len() as int {
        lemma_ascii_next_not_cont(bytes, i);
        is_char_boundary_iff_not_is_continuation_byte(bytes, i + 1);
    } else {
        is_char_boundary_start_end_of_seq(bytes);
    }
}

/// A name-byte run starting at a character boundary ends at one.
proof fn lemma_name_run_boundary(bytes: Seq<u8>, cursor: int)
    requires
        valid_utf8(bytes),
        0 <= cursor <= bytes.len() as int,
        is_char_boundary(bytes, cursor),
    ensures is_char_boundary(bytes, name_run(bytes, cursor)),
    decreases bytes.len() - cursor,
{
    if cursor < bytes.len() as int && crate::spec::is_name_byte(bytes[cursor]) {
        assert(bytes[cursor] < 0x80);
        lemma_ascii_successor_boundary(bytes, cursor);
        lemma_name_run_boundary(bytes, cursor + 1);
    }
}

/// A whitespace run starting at a character boundary ends at one.
proof fn lemma_ws_run_boundary(bytes: Seq<u8>, cursor: int)
    requires
        valid_utf8(bytes),
        0 <= cursor <= bytes.len() as int,
        is_char_boundary(bytes, cursor),
    ensures is_char_boundary(bytes, ws_run(bytes, cursor)),
    decreases bytes.len() - cursor,
{
    if cursor < bytes.len() as int && crate::spec::is_whitespace(bytes[cursor]) {
        assert(bytes[cursor] < 0x80);
        lemma_ascii_successor_boundary(bytes, cursor);
        lemma_ws_run_boundary(bytes, cursor + 1);
    }
}

/// Every position the scan can report in a closed or invalid result is a
/// character boundary when the input is valid UTF-8.
proof fn lemma_scan_contract_char_boundaries(
    bytes: Seq<u8>,
    start: int,
    result: PlaceholderScan,
)
    requires
        valid_utf8(bytes),
        scan_contract(bytes, start, result),
    ensures
        match result {
            PlaceholderScan::Closed { close, hint } => {
                &&& is_char_boundary(bytes, close as int)
                &&& is_char_boundary(bytes, close as int + 1)
                &&& match hint {
                    Some((hint_start, hint_close)) => {
                        &&& is_char_boundary(bytes, hint_start as int)
                        &&& hint_close == close
                        &&& is_char_boundary(bytes, hint_close as int)
                    }
                    None => true,
                }
            }
            PlaceholderScan::InvalidHint { at } => is_char_boundary(bytes, at as int),
            PlaceholderScan::Unterminated => true,
        },
{
    let name_end = name_run(bytes, start + 1);
    let after_whitespace = ws_run(bytes, name_end);
    assert(bytes[start] == b'{');
    assert(start < bytes.len() as int);
    lemma_ascii_successor_boundary(bytes, start);
    lemma_name_run_boundary(bytes, start + 1);
    lemma_ws_run_boundary(bytes, name_end);
    if after_whitespace < bytes.len() as int && bytes[after_whitespace] == b':' {
        assert(bytes[after_whitespace] < 0x80);
        lemma_ascii_successor_boundary(bytes, after_whitespace);
        match result {
            PlaceholderScan::Closed { close, hint } => {
                let hint = hint.unwrap();
                let (hint_start, hint_close) = hint;
                assert(bytes[hint_close as int] == b'}');
                assert(bytes[hint_close as int] < 0x80);
                lemma_ascii_successor_boundary(bytes, hint_close as int);
                assert(hint_close == close);
                assert(hint_start as int == after_whitespace + 1);
            }
            PlaceholderScan::InvalidHint { at } => {
                assert(bytes[at as int] == b'{' || bytes[at as int] == b'\\');
                assert(bytes[at as int] < 0x80);
                lemma_ascii_successor_boundary(bytes, at as int);
            }
            PlaceholderScan::Unterminated => {}
        }
    } else {
        match result {
            PlaceholderScan::Closed { close, hint } => {
                assert(hint.is_none());
                assert(bytes[close as int] == b'}');
                assert(bytes[close as int] < 0x80);
                lemma_ascii_successor_boundary(bytes, close as int);
            }
            PlaceholderScan::Unterminated => {}
            PlaceholderScan::InvalidHint { .. } => {
                assert(false);
            }
        }
    }
}

}
