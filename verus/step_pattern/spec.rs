//! Specifications for the step-pattern placeholder scan and projection kernel.
//!
//! `scan_name_contract` and `skip_whitespace_contract` state progress, bounds
//! and accepted byte classes for the two helper runs: every byte a scan steps
//! over is accepted by the byte predicate, an in-bounds byte it leaves behind
//! is rejected, and the name run starts one byte after `start`.
//! `hint_contract` classifies the hint scan by the first byte that ends the
//! hint: an ordinary prefix, then `}`, `{`, or an escaped brace.
//! `balanced_contract` states that the balanced-brace body scan closes at the
//! first `}` whose prefix has zero brace balance, and that every earlier `}`
//! closed a nested group; reaching the end of input is the only other outcome.
//! `scan_contract` is the postcondition of the production `scan_placeholder`
//! and composes the hint and balanced-body contracts. `indices_contract` is
//! the postcondition of `placeholder_indices`: the projection keeps every
//! `true` flag exactly once, in source order, with length equal to the count.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::kernel::{HintScan, PlaceholderScan};

verus! {

/// Whether `byte` may continue a placeholder name.
pub open spec fn is_name_byte(byte: u8) -> bool {
    (b'A' <= byte && byte <= b'Z')
        || (b'a' <= byte && byte <= b'z')
        || (b'0' <= byte && byte <= b'9')
        || byte == b'_'
}

/// Whether `byte` is ASCII whitespace.
pub open spec fn is_whitespace(byte: u8) -> bool {
    byte == b' ' || byte == b'\t' || byte == b'\n' || byte == 0x0c || byte == b'\r'
}

/// Whether `i` is an in-bounds offset of `bytes`.
pub open spec fn in_bounds(bytes: Seq<u8>, i: int) -> bool { 0 <= i < bytes.len() as int }

/// Every byte of `bytes[start..cursor)` is a name byte; the empty prefix at
/// `start + 1` is trivially covered.
pub open spec fn scan_name_prefix(bytes: Seq<u8>, start: int, cursor: int) -> bool {
    &&& start < cursor <= bytes.len() as int
    &&& names_present(bytes, start + 1, cursor)
}

/// Recursive brace-free prefix helper: every byte of `bytes[start..cursor)`
/// is not a brace.
pub open spec fn braces_absent(bytes: Seq<u8>, start: int, cursor: int) -> bool
    decreases cursor - start,
{
    if cursor <= start + 1 {
        true
    } else {
        braces_absent(bytes, start, cursor - 1)
            && bytes[cursor - 1] != b'{' && bytes[cursor - 1] != b'}'
    }
}

/// Recursive name-byte prefix helper.
pub open spec fn names_present(bytes: Seq<u8>, start: int, cursor: int) -> bool
    decreases cursor - start,
{
    if cursor <= start {
        true
    } else {
        names_present(bytes, start, cursor - 1)
            && is_name_byte(bytes[cursor - 1])
    }
}

/// A name-byte prefix classifies every position in it as a name byte.
pub proof fn names_unfold(bytes: Seq<u8>, start: int, cursor: int, j: int)
    requires
        start <= cursor,
        names_present(bytes, start, cursor),
        start <= j < cursor,
    ensures
        is_name_byte(bytes[j]),
    decreases cursor - start,
{
    if cursor <= start {
        assert(false);
    } else if j >= cursor - 1 {
        assert(j == cursor - 1);
        assert(names_present(bytes, start, cursor) == (names_present(bytes, start, cursor - 1)
            && is_name_byte(bytes[cursor - 1])));
    } else {
        names_unfold(bytes, start, cursor - 1, j);
    }
}

/// Recursive whitespace prefix helper.
pub open spec fn spaces_present(bytes: Seq<u8>, index: int, cursor: int) -> bool
    decreases cursor - index,
{
    if cursor <= index {
        true
    } else {
        spaces_present(bytes, index, cursor - 1)
            && is_whitespace(bytes[cursor - 1])
    }
}

/// Folding: the span up to `start + 1` is brace-free.
pub proof fn braces_absent_init(bytes: Seq<u8>, start: int)
    requires
        0 <= start,
    ensures
        braces_absent(bytes, start, start),
        braces_absent(bytes, start, start + 1),
{
    assert(braces_absent(bytes, start, start));
    assert(braces_absent(bytes, start, start + 1));
}

/// Folding: a name prefix extended by a name byte stays a name prefix.
/// `start + 1 <= cursor` when the prefix is non-empty; the empty case is
/// handled by `name_prefix_init`.
pub proof fn name_prefix_fold(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start < cursor < bytes.len() as int,
        is_name_byte(bytes[cursor]),
        scan_name_prefix(bytes, start, cursor),
        braces_absent(bytes, start, cursor),
    ensures
        scan_name_prefix(bytes, start, cursor + 1),
        braces_absent(bytes, start, cursor + 1),
{
    assert(!is_name_byte(b'{') && !is_name_byte(b'}')) by (compute);
    assert(bytes[cursor] != b'{' && bytes[cursor] != b'}');
    crate::spec::braces_absent_extend(bytes, start, cursor);
}

/// Folding: the initial name prefix at `start + 1` holds when the byte at
/// `start` is not a brace.
pub proof fn name_prefix_init(bytes: Seq<u8>, start: int)
    requires
        0 <= start < bytes.len() as int,
    ensures
        names_present(bytes, start + 1, start + 1),
{
    assert(names_present(bytes, start + 1, start + 1));
}

/// Postcondition of the name run scan.
///
/// The run starts at `start + 1`, advances one byte per name byte, and stops
/// at the first non-name byte or the end of input. Every byte of the run is
/// a name byte, and name bytes are never braces.
pub open spec fn scan_name_contract(bytes: Seq<u8>, start: int, result: int) -> bool {
    &&& 0 <= start < bytes.len() as int
    &&& scan_name_prefix(bytes, start, result)
    &&& (result < bytes.len() as int ==> !is_name_byte(bytes[result]))
    &&& braces_absent(bytes, start, result)
}

/// Every byte of `bytes[index..cursor)` is ASCII whitespace.
pub open spec fn skip_ws_prefix(bytes: Seq<u8>, index: int, cursor: int) -> bool {
    &&& 0 <= index <= cursor <= bytes.len() as int
    &&& forall|k: int| index <= k < cursor ==> is_whitespace(#[trigger] bytes[k])
    &&& braces_absent(bytes, index, cursor)
}

/// Postcondition of the whitespace run scan.
///
/// The run starts at `index`, advances one byte per whitespace byte, and stops
/// at the first non-whitespace byte or the end of input. The whitespace set
/// is exactly ASCII whitespace, so a stopped run contains no brace.
pub open spec fn skip_whitespace_contract(bytes: Seq<u8>, index: int, result: int) -> bool {
    &&& skip_ws_prefix(bytes, index, result)
    &&& (result < bytes.len() as int ==> !is_whitespace(bytes[result]))
    &&& forall|k: int| index <= k < result ==> bytes[k] != b'{' && bytes[k] != b'}'
}

/// Whether `cursor` begins an escaped brace.
pub open spec fn escaped_brace_at(bytes: Seq<u8>, cursor: int) -> bool {
    in_bounds(bytes, cursor)
        && bytes[cursor] == b'\\'
        && cursor + 1 < bytes.len() as int
        && (bytes[cursor + 1] == b'{' || bytes[cursor + 1] == b'}')
}

/// Whether `byte` is an ordinary hint byte: `{` and `}` always end a hint,
/// and a backslash may start an escaped brace the scan rejects.
pub open spec fn is_hint_byte(byte: u8) -> bool {
    byte != b'{' && byte != b'}' && byte != b'\\'
}

/// The scan may step over `bytes[k]`: the byte is an ordinary hint byte, or
/// a backslash whose following byte is not an escaped brace.
pub open spec fn hint_step_ok(bytes: Seq<u8>, k: int) -> bool {
    0 <= k < bytes.len() as int
        && bytes[k] != b'{'
        && bytes[k] != b'}'
        && (bytes[k] != b'\\'
            || k + 1 >= bytes.len() as int
            || (bytes[k + 1] != b'{' && bytes[k + 1] != b'}'))
}

/// Recursive specification of a clean hint prefix ending at `cursor`: every
/// step at `k` in `hint_start..cursor` was accepted by the scan. A backslash
/// step is accepted at the moment it is taken only if `cursor` is the end of
/// input (so the backslash is the last byte the scan reads) or the next byte
/// is not a brace; because the scan re-checks the byte before advancing, a
/// backslash that is followed by a brace is outside the clean prefix.
pub open spec fn hint_prefix_clean(bytes: Seq<u8>, hint_start: int, cursor: int) -> bool
    decreases cursor - hint_start,
{
    if cursor <= hint_start {
        true
    } else {
        hint_prefix_clean(bytes, hint_start, cursor - 1) && hint_can_advance(bytes, cursor - 1)
    }
}

/// The scan never advances past a backslash whose next byte is a brace; every
/// other byte may be stepped over.
pub open spec fn hint_can_advance(bytes: Seq<u8>, k: int) -> bool {
    0 <= k < bytes.len() as int
        && (bytes[k] != b'\\'
            || k + 1 >= bytes.len() as int
            || (bytes[k + 1] != b'{' && bytes[k + 1] != b'}'))
}

/// The hint scan that starts at `hint_start` closes at `close`: every earlier
/// byte is an ordinary hint byte and `bytes[close]` is `}`.
pub open spec fn hint_closes_at(
    bytes: Seq<u8>,
    expected_start: int,
    hint_start: int,
    close: int,
) -> bool {
    &&& hint_start == expected_start
    &&& hint_start <= close < bytes.len() as int
    &&& hint_prefix_clean(bytes, hint_start, close)
    &&& bytes[close] == b'}'
}

/// The hint scan that starts at `hint_start` fails at `at`: `bytes[at]` is `{`
/// or a backslash escaping a brace.
pub open spec fn hint_invalid_at(bytes: Seq<u8>, hint_start: int, at: int) -> bool {
    &&& hint_start <= at < bytes.len() as int
    &&& (bytes[at] == b'{' || (bytes[at] == b'\\'
        && at + 1 < bytes.len() as int && (bytes[at + 1] == b'{' || bytes[at + 1] == b'}')))
}

/// The hint scan fails at the first `{` or escaped brace after `hint_start`,
/// with an ordinary hint prefix before it.
pub open spec fn hint_invalid_first(bytes: Seq<u8>, hint_start: int, at: int) -> bool {
    &&& hint_invalid_at(bytes, hint_start, at)
    &&& hint_prefix_clean(bytes, hint_start, at)
}

/// The hint scan reaches the end of the input without another terminator.
pub open spec fn hint_unterminated(bytes: Seq<u8>, hint_start: int) -> bool {
    &&& hint_start <= bytes.len() as int
    &&& hint_prefix_clean(bytes, hint_start, bytes.len() as int)
}

/// Postcondition of the hint scan.
pub open spec fn hint_contract(bytes: Seq<u8>, colon: int, result: HintScan) -> bool {
    match result {
        HintScan::Closed { start: hint_start, close } =>
            hint_closes_at(bytes, colon + 1, hint_start as int, close as int),
        HintScan::Invalid { at } => hint_invalid_first(bytes, colon + 1, at as int),
        HintScan::Unterminated => hint_unterminated(bytes, colon + 1),
    }
}

/// The scan's three checks at `k` yield `hint_step_ok(bytes, k)`.
pub proof fn lemma_step_ok_from_checks(bytes: Seq<u8>, k: int)
    requires
        0 <= k < bytes.len() as int,
        bytes[k] != b'{',
        bytes[k] != b'}',
        bytes[k] != b'\\'
            || k + 1 >= bytes.len() as int
            || (bytes[k + 1] != b'{' && bytes[k + 1] != b'}'),
    ensures
        hint_step_ok(bytes, k),
{
}

pub use crate::balance_spec::{
    as_ints, braces_absent_extend, hint_split_step, hint_unfold_step, balance, balance_nonnegative, balanced_closed_at, balanced_contract,
    balanced_unterminated, indices_contract, indices_ref, no_early_close, scan_contract,
    true_count,
};

}
