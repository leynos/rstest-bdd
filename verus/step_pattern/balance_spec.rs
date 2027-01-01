//! Brace-balance and projection specifications for the step-pattern kernel.
//!
//! `balance` and its `no_early_close`/`balance_nonnegative` invariants are
//! the facts the balanced-brace body scan needs; `balanced_contract` composes
//! them into the scan postcondition.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::kernel::PlaceholderScan;
use crate::spec::{
    braces_absent, escaped_brace_at, hint_closes_at, hint_invalid_first,
    hint_prefix_clean, hint_step_ok, hint_unterminated, is_hint_byte, is_name_byte, is_whitespace,
    name_prefix_fold, names_present, names_unfold, scan_name_contract, scan_name_prefix,
    skip_whitespace_contract, skip_ws_prefix,
};

verus! {

/// Whether `i` is an in-bounds offset of `bytes`.
pub open spec fn in_bounds(bytes: Seq<u8>, i: int) -> bool { 0 <= i < bytes.len() as int }

/// Brace balance of `bytes[start..end]`: an opening brace adds one, a closing
/// brace subtracts one. The scan's `depth` mirrors this definition.
pub open spec fn balance(bytes: Seq<u8>, start: int, end: int) -> int
    decreases end - start,
{
    if end <= start {
        0
    } else if bytes[end - 1] == b'{' {
        balance(bytes, start, end - 1) + 1
    } else if bytes[end - 1] == b'}' {
        balance(bytes, start, end - 1) - 1
    } else {
        balance(bytes, start, end - 1)
    }
}

/// No closing brace starts a balanced body in `bytes[start..cursor)`: every
/// `}` in that range was preceded by a positive balance.
pub open spec fn no_early_close(bytes: Seq<u8>, start: int, cursor: int) -> bool {
    forall|k: int| start <= k < cursor && bytes[k] == b'}' ==> balance(bytes, start, k) > 0
}

/// `bytes[start..cursor)` never carries a negative brace balance.
pub open spec fn balance_nonnegative(bytes: Seq<u8>, start: int, cursor: int) -> bool {
    forall|k: int| start <= k <= cursor ==> balance(bytes, start, k) >= 0
}

/// A balanced scan from `start` closes at `close`: the first zero-balance
/// `}` after `start`, with no earlier close.
pub open spec fn balanced_closed_at(bytes: Seq<u8>, start: int, close: int) -> bool {
    &&& start <= close < bytes.len() as int
    &&& bytes[close] == b'}'
    &&& balance(bytes, start, close) == 0
    &&& balance_nonnegative(bytes, start, close)
    &&& no_early_close(bytes, start, close)
}

/// A balanced scan from `start` reaches the end of input without closing:
/// the brace balance never drops and every `}` closed a nested group.
pub open spec fn balanced_unterminated(bytes: Seq<u8>, start: int) -> bool {
    &&& start <= bytes.len() as int
    &&& balance_nonnegative(bytes, start, bytes.len() as int)
    &&& no_early_close(bytes, start, bytes.len() as int)
}

/// Postcondition of the balanced-brace body scan.
pub open spec fn balanced_contract(bytes: Seq<u8>, start: int, result: PlaceholderScan) -> bool {
    match result {
        PlaceholderScan::Closed { close, hint } => {
            &&& hint.is_none()
            &&& balanced_closed_at(bytes, start, close as int)
        }
        PlaceholderScan::Unterminated => balanced_unterminated(bytes, start),
        PlaceholderScan::InvalidHint { .. } => false,
    }
}

/// The end of the maximal name-byte run starting at `cursor`.
pub open spec fn name_run(bytes: Seq<u8>, cursor: int) -> int
    decreases if cursor < bytes.len() as int {
        (bytes.len() as int - cursor) as nat
    } else {
        0
    },
{
    if cursor < bytes.len() as int && is_name_byte(bytes[cursor]) {
        name_run(bytes, cursor + 1)
    } else {
        cursor
    }
}

/// The end of the maximal ASCII-whitespace run starting at `cursor`.
pub open spec fn ws_run(bytes: Seq<u8>, cursor: int) -> int
    decreases if cursor < bytes.len() as int {
        (bytes.len() as int - cursor) as nat
    } else {
        0
    },
{
    if cursor < bytes.len() as int && is_whitespace(bytes[cursor]) {
        ws_run(bytes, cursor + 1)
    } else {
        cursor
    }
}

/// The full contract the production `scan_placeholder` satisfies.
///
/// Progress and valid boundaries: the input opens with `{`. The name run
/// starting after it and the following ASCII-whitespace run are the unique
/// reference runs `name_run` and `ws_run`. If the byte after the whitespace
/// run is `:`, the scan is the hint scan: a hint result closes at the first
/// `}` (with a clean ordinary-hint prefix), reports the first `{` or escaped
/// brace, or reaches the end of input with a clean prefix. Otherwise the scan
/// is the balanced-body scan: a closed result is the first zero-balance `}`
/// after the whitespace run, and an unterminated result means the balance
/// never went negative and no earlier `}` closed the body. An invalid hint is
/// impossible without a colon, and a closed hint is impossible without a
/// colon. Byte classes: name bytes are ASCII alphanumerics or `_`, whitespace
/// is the ASCII whitespace set, and hint bytes are neither braces nor
/// backslash.
pub open spec fn scan_contract(bytes: Seq<u8>, start: int, result: PlaceholderScan) -> bool {
    &&& in_bounds(bytes, start)
    &&& bytes[start] == b'{'
    &&& {
        let name_end = name_run(bytes, start + 1);
        let after_whitespace = ws_run(bytes, name_end);
        &&& if after_whitespace < bytes.len() as int && bytes[after_whitespace] == b':' {
            match result {
                PlaceholderScan::Closed { close, hint } => match hint {
                    Some((hint_start, hint_close)) => {
                        &&& hint_close == close
                        &&& hint_closes_at(
                            bytes,
                            after_whitespace + 1,
                            hint_start as int,
                            hint_close as int,
                        )
                    }
                    None => false,
                },
                PlaceholderScan::InvalidHint { at } => {
                    hint_invalid_first(bytes, after_whitespace + 1, at as int)
                }
                PlaceholderScan::Unterminated => hint_unterminated(bytes, after_whitespace + 1),
            }
        } else {
            match result {
                PlaceholderScan::Closed { close, hint } => {
                    &&& hint.is_none()
                    &&& balanced_closed_at(bytes, after_whitespace, close as int)
                }
                PlaceholderScan::Unterminated => balanced_unterminated(bytes, after_whitespace),
                PlaceholderScan::InvalidHint { .. } => false,
            }
        }
    }
}

/// Isolating a proof context: a byte known to be `{` is not `}`.
pub proof fn lemma_brace_constants_distinct()
    ensures
        b'{' != b'}',
{
}

/// Folding: a brace-free prefix extended by a non-brace byte stays
/// brace-free.
pub proof fn braces_absent_extend(bytes: Seq<u8>, start: int, cursor: int)
    requires
        start <= cursor < bytes.len() as int,
        braces_absent(bytes, start, cursor),
        bytes[cursor] != b'{' && bytes[cursor] != b'}',
    ensures
        braces_absent(bytes, start, cursor + 1),
{
}

/// Folding: two adjacent brace-free spans are a brace-free span.
pub proof fn braces_absent_concat(bytes: Seq<u8>, start: int, mid: int, end: int)
    requires
        0 <= start <= mid <= end <= bytes.len() as int,
        braces_absent(bytes, start, mid),
        braces_absent(bytes, mid, end),
        forall|j: int| mid <= j < end ==> bytes[j] != b'{' && bytes[j] != b'}',
    ensures
        braces_absent(bytes, start, end),
    decreases end,
{
    if end <= mid {
        assert(braces_absent(bytes, start, end));
    } else {
        braces_absent_concat(bytes, start, mid, end - 1);
        assert(braces_absent(bytes, start, end - 1));
        assert(bytes[end - 1] != b'{' && bytes[end - 1] != b'}');
        assert(braces_absent(bytes, start, end));
    }
}

/// Unfolding: a non-empty clean prefix is its predecessor plus `hint_step_ok`.
pub proof fn hint_unfold_step(bytes: Seq<u8>, hint_start: int, at: int)
    requires
        0 <= hint_start < at <= bytes.len() as int,
        hint_prefix_clean(bytes, hint_start, at),
    ensures
        hint_prefix_clean(bytes, hint_start, at - 1),
        hint_step_ok(bytes, at - 1),
{
}

/// Folding: the recursive predicate accepts one more step.
pub proof fn hint_split_step(bytes: Seq<u8>, hint_start: int, cursor: int)
    requires
        0 <= hint_start <= cursor < bytes.len() as int,
        hint_prefix_clean(bytes, hint_start, cursor),
        hint_step_ok(bytes, cursor),
    ensures
        hint_prefix_clean(bytes, hint_start, cursor + 1),
{
}

}
