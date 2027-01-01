//! Lemmas used by the placeholder scan and projection kernel's proof blocks.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecNeg, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::kernel::{HintScan, PlaceholderScan};
use crate::spec::{balance, hint_prefix_clean, is_hint_byte, is_name_byte, is_whitespace, no_early_close};

verus! {

broadcast use vstd::seq::group_seq_axioms;

/// A name byte extends the name prefix.
pub proof fn lemma_scan_name_prefix_step(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start < cursor < bytes.len() as int,
        bytes[cursor] != b'{',
        is_name_byte(bytes[cursor]),
        crate::spec::scan_name_prefix(bytes, start, cursor),
        crate::spec::braces_absent(bytes, start, cursor),
    ensures
        crate::spec::scan_name_prefix(bytes, start, cursor + 1),
        crate::spec::braces_absent(bytes, start, cursor + 1),
{
    crate::spec::name_prefix_fold(bytes, start, cursor);
}

/// A whitespace byte extends the whitespace prefix.
pub proof fn lemma_skip_ws_prefix_step(bytes: Seq<u8>, index: int, cursor: int)
    requires
        index <= cursor < bytes.len() as int,
        is_whitespace(bytes[cursor]),
        crate::spec::skip_ws_prefix(bytes, index, cursor),
    ensures
        crate::spec::skip_ws_prefix(bytes, index, cursor + 1),
{
    crate::spec::braces_absent_extend(bytes, index, cursor);
}

/// A byte whose three scan checks pass extends a clean hint prefix.
pub proof fn lemma_hint_prefix_clean_step(bytes: Seq<u8>, hint_start: int, cursor: int)
    requires
        0 <= hint_start <= cursor < bytes.len() as int,
        bytes[cursor] != b'{',
        bytes[cursor] != b'}',
        bytes[cursor] != b'\\'
            || cursor + 1 >= bytes.len() as int
            || (bytes[cursor + 1] != b'{' && bytes[cursor + 1] != b'}'),
        hint_prefix_clean(bytes, hint_start, cursor),
    ensures
        hint_prefix_clean(bytes, hint_start, cursor + 1),
{
    crate::spec::lemma_step_ok_from_checks(bytes, cursor);
    crate::spec::hint_split_step(bytes, hint_start, cursor);
}

/// A closing brace at `cursor` closes the hint that started at `hint_start`.
pub proof fn lemma_hint_closes(bytes: Seq<u8>, hint_start: int, cursor: int)
    requires
        hint_start <= cursor < bytes.len() as int,
        bytes[cursor] == b'}',
        hint_prefix_clean(bytes, hint_start, cursor),
    ensures
        crate::spec::hint_closes_at(bytes, hint_start, hint_start, cursor),
{
}

/// An opening brace at `cursor` makes the hint invalid there.
pub proof fn lemma_hint_invalid_open(bytes: Seq<u8>, hint_start: int, cursor: int)
    requires
        0 <= hint_start <= cursor < bytes.len() as int,
        bytes[cursor] == b'{',
        hint_prefix_clean(bytes, hint_start, cursor),
    ensures
        crate::spec::hint_invalid_first(bytes, hint_start, cursor),
{
}

/// An escaped brace at `cursor` makes the hint invalid there.
pub proof fn lemma_hint_invalid_escape(bytes: Seq<u8>, hint_start: int, cursor: int)
    requires
        0 <= hint_start <= cursor < bytes.len() as int,
        bytes[cursor] == b'\\',
        cursor + 1 < bytes.len() as int,
        bytes[cursor + 1] == b'{' || bytes[cursor + 1] == b'}',
        hint_prefix_clean(bytes, hint_start, cursor),
    ensures
        crate::spec::hint_invalid_first(bytes, hint_start, cursor),
{
}

/// The balanced-scan depth never exceeds the scanned span: every byte adds
/// at most one to the balance and the balance starts at zero.
pub proof fn lemma_balance_upper(bytes: Seq<u8>, start: int, cursor: int)
    requires
        start <= cursor,
    ensures
        balance(bytes, start, cursor) <= cursor - start,
    decreases cursor - start,
{
    if cursor <= start {
        assert(balance(bytes, start, cursor) <= 0);
    } else {
        lemma_balance_upper(bytes, start, cursor - 1);
        assert(balance(bytes, start, cursor - 1) <= cursor - 1 - start);
    }
}

/// A balanced-scan close at depth zero is the first zero-balance `}`: the
/// close itself has balance -1 and every later position is at least -1, and
/// the prefix before the close never went negative.
pub proof fn lemma_close_at_zero(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start <= cursor < bytes.len() as int,
        bytes[cursor] == b'}',
        balance(bytes, start, cursor) == 0,
        crate::spec::balance_nonnegative(bytes, start, cursor),
        no_early_close(bytes, start, cursor),
    ensures
        crate::spec::balanced_closed_at(bytes, start, cursor),
{
}

/// A byte that is neither `{` nor `}` keeps the brace facts.
pub proof fn lemma_push_other(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start <= cursor < bytes.len() as int,
        bytes[cursor] != b'{',
        bytes[cursor] != b'}',
        crate::spec::balance_nonnegative(bytes, start, cursor),
        no_early_close(bytes, start, cursor),
    ensures

        crate::spec::balance_nonnegative(bytes, start, cursor + 1),
        no_early_close(bytes, start, cursor + 1),
        balance(bytes, start, cursor + 1) == balance(bytes, start, cursor),
{
    assert(balance(bytes, start, cursor + 1) == balance(bytes, start, cursor));
    lemma_balance_nonneg_step(bytes, start, cursor);
    assert forall|k: int| start <= k < cursor + 1 && bytes[k] == b'}' implies
        balance(bytes, start, k) > 0 by {
        if k < cursor {
            assert(balance(bytes, start, k) > 0);
        } else {
            assert(k == cursor);
            assert(bytes[k] == b'}');
            assert(balance(bytes, start, k) > 0);
        }
    }
}

/// An opening brace raises the balance; no close is introduced.
pub proof fn lemma_push_open(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start <= cursor < bytes.len() as int,
        bytes[cursor] == b'{',
        crate::spec::balance_nonnegative(bytes, start, cursor),
        no_early_close(bytes, start, cursor),
    ensures

        crate::spec::balance_nonnegative(bytes, start, cursor + 1),
        no_early_close(bytes, start, cursor + 1),
        balance(bytes, start, cursor + 1) == balance(bytes, start, cursor) + 1,
{
    assert(balance(bytes, start, cursor + 1) == balance(bytes, start, cursor) + 1);
    assert(balance(bytes, start, cursor) >= 0);
    lemma_balance_nonneg_step(bytes, start, cursor);
    assert forall|k: int| start <= k < cursor + 1 && bytes[k] == b'}' implies
        balance(bytes, start, k) > 0 by {
        if k < cursor {
            assert(balance(bytes, start, k) > 0);
        } else {
            assert(k == cursor);
            assert(bytes[k] == b'}');
            assert(balance(bytes, start, k) > 0);
        }
    }
}

/// A closing brace at positive balance lowers the balance; the close itself
/// witnesses the no-early-close fact.
pub proof fn lemma_push_close_positive(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start <= cursor < bytes.len() as int,
        bytes[cursor] == b'}',
        balance(bytes, start, cursor) > 0,
        crate::spec::balance_nonnegative(bytes, start, cursor),
        no_early_close(bytes, start, cursor),
    ensures

        crate::spec::balance_nonnegative(bytes, start, cursor + 1),
        no_early_close(bytes, start, cursor + 1),
        balance(bytes, start, cursor + 1) == balance(bytes, start, cursor) - 1,
{
    assert(balance(bytes, start, cursor + 1) == balance(bytes, start, cursor) - 1);
    lemma_balance_nonneg_step(bytes, start, cursor);
    assert forall|k: int| start <= k < cursor + 1 && bytes[k] == b'}' implies
        balance(bytes, start, k) > 0 by {
        if k < cursor {
            assert(balance(bytes, start, k) > 0);
        } else {
            assert(k == cursor);
            assert(bytes[k] == b'}');
            assert(balance(bytes, start, k) > 0);
        }
    }
}

/// One step of the balance non-negativity argument: the scan already kept
/// every earlier balance non-negative and `bytes[cursor]` does not drive the
/// balance below zero.
pub proof fn lemma_balance_nonneg_step(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start <= cursor < bytes.len() as int,
        crate::spec::balance_nonnegative(bytes, start, cursor),
        bytes[cursor] != b'}' || balance(bytes, start, cursor) > 0,
    ensures
        crate::spec::balance_nonnegative(bytes, start, cursor + 1),
{
    assert(balance(bytes, start, cursor) >= 0);
    assert(balance(bytes, start, cursor + 1) == if bytes[cursor] == b'{' {
        balance(bytes, start, cursor) + 1
    } else if bytes[cursor] == b'}' {
        balance(bytes, start, cursor) - 1
    } else {
        balance(bytes, start, cursor)
    });
    assert(balance(bytes, start, cursor + 1) >= 0);
    assert forall|k: int| start <= k <= cursor + 1 implies balance(bytes, start, k) >= 0 by {
        if k <= cursor {
            assert(balance(bytes, start, k) >= 0);
        }
    }
}

/// Name bytes and ASCII whitespace are never braces, so the name run and the
/// whitespace run after `start` are brace-free.
pub proof fn lemma_prefix_brace_free(bytes: Seq<u8>, start: int, name_end: int, after_whitespace: int)
    requires
        0 <= start < bytes.len() as int,
        bytes[start] == b'{',
        crate::spec::scan_name_contract(bytes, start, name_end),
        crate::spec::skip_whitespace_contract(bytes, name_end, after_whitespace),
    ensures
        forall|j: int| start < j < after_whitespace ==> bytes[j] != b'{' && bytes[j] != b'}',
{
    assert(!is_name_byte(b'{') && !is_name_byte(b'}')) by (compute);
    assert(!is_whitespace(b'{') && !is_whitespace(b'}')) by (compute);
    assert forall|j: int| start < j < after_whitespace implies bytes[j] != b'{' && bytes[j] != b'}' by {
        if j < name_end {
            crate::spec::names_unfold(bytes, start + 1, name_end, j);
            assert(is_name_byte(bytes[j]));
        } else {
            assert(is_whitespace(bytes[j]));
        }
    }
}

/// A balanced body result yields a `scan_contract` result once the name and
/// whitespace runs are known to end at the body start.
pub proof fn lemma_body_conjunction(
    bytes: Seq<u8>,
    start: int,
    name_end: int,
    after_whitespace: int,
    result: PlaceholderScan,
)
    requires
        0 <= start < bytes.len() as int,
        bytes[start] == b'{',
        crate::spec::scan_name_contract(bytes, start, name_end),
        crate::spec::skip_whitespace_contract(bytes, name_end, after_whitespace),
        after_whitespace == bytes.len() as int || bytes[after_whitespace] != b':',
        crate::spec::balanced_contract(bytes, after_whitespace, result),
    ensures
        crate::spec::scan_contract(bytes, start, result),
{
    lemma_name_run_end(bytes, start, name_end);
    lemma_ws_run_end(bytes, name_end, after_whitespace);
    assert(!(after_whitespace < bytes.len() as int && bytes[after_whitespace] == b':'));
    match result {
        PlaceholderScan::Closed { close, hint } => {
            assert(hint.is_none());
            assert(crate::spec::balanced_closed_at(bytes, after_whitespace, close as int));
        }
        PlaceholderScan::Unterminated => {}
        PlaceholderScan::InvalidHint { .. } => {
            assert(false);
        }
    }
}

/// A hint-scan result yields a `scan_contract` result when the colon sits at
/// `after_whitespace`.
pub proof fn lemma_hint_case(
    bytes: Seq<u8>,
    start: int,
    name_end: int,
    after_whitespace: int,
    result: HintScan,
)
    requires
        0 <= start < bytes.len() as int,
        bytes[start] == b'{',
        crate::spec::scan_name_contract(bytes, start, name_end),
        crate::spec::skip_whitespace_contract(bytes, name_end, after_whitespace),
        after_whitespace < bytes.len() as int,
        bytes[after_whitespace] == b':',
        crate::spec::hint_contract(bytes, after_whitespace, result),
    ensures
        crate::spec::scan_contract(bytes, start, match result {
            HintScan::Closed { start: hint_start, close } => PlaceholderScan::Closed {
                close,
                hint: Some((hint_start, close)),
            },
            HintScan::Invalid { at } => PlaceholderScan::InvalidHint { at },
            HintScan::Unterminated => PlaceholderScan::Unterminated,
        }),
{
    lemma_name_run_end(bytes, start, name_end);
    lemma_ws_run_end(bytes, name_end, after_whitespace);
    assert(after_whitespace < bytes.len() as int && bytes[after_whitespace] == b':');
    match result {
        HintScan::Closed { start: hint_start, close } => {
            assert(crate::spec::hint_closes_at(
                bytes,
                after_whitespace + 1,
                hint_start as int,
                close as int,
            ));
        }
        HintScan::Invalid { at } => {
            assert(crate::spec::hint_invalid_first(bytes, after_whitespace + 1, at as int));
        }
        HintScan::Unterminated => {
            assert(crate::spec::hint_unterminated(bytes, after_whitespace + 1));
        }
    }
}

pub use crate::run_lemmas::{
    lemma_name_run_end, lemma_name_run_skip, lemma_spaces_present_from_forall, lemma_ws_run_end,
    lemma_ws_run_skip,
};

pub use crate::projection_lemmas::{
    lemma_contains_name_match, lemma_distinct_match_push, lemma_occ_view_step, lemma_occs_push,
};

}
