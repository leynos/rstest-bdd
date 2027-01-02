//! Run-endpoint lemmas for the name and whitespace scans.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::spec::{is_name_byte, is_whitespace};

verus! {

/// Skipping a prefix of name bytes leaves `name_run` unchanged.
pub proof fn lemma_name_run_skip(bytes: Seq<u8>, start: int, cursor: int)
    requires
        0 <= start <= cursor <= bytes.len() as int,
        crate::spec::names_present(bytes, start, cursor),
    ensures
        crate::spec::name_run(bytes, start) == crate::spec::name_run(bytes, cursor),
    decreases cursor - start,
{
    if cursor <= start {
    } else {
        lemma_name_run_skip(bytes, start, cursor - 1);
        assert(crate::spec::names_present(bytes, start, cursor - 1));
        assert(is_name_byte(bytes[cursor - 1]));
        assert(cursor - 1 < bytes.len() as int);
        assert(crate::spec::name_run(bytes, cursor - 1) == crate::spec::name_run(bytes, cursor));
    }
}

/// The name-run scan returns `name_run`.
pub proof fn lemma_name_run_end(bytes: Seq<u8>, start: int, result: int)
    requires
        0 <= start < bytes.len() as int,
        crate::spec::scan_name_contract(bytes, start, result),
    ensures
        result == crate::spec::name_run(bytes, start + 1),
{
    assert(crate::spec::scan_name_prefix(bytes, start, result));
    lemma_name_run_skip(bytes, start + 1, result);
    if result < bytes.len() as int {
        assert(!is_name_byte(bytes[result]));
    }
    assert(crate::spec::name_run(bytes, result) == result);
}

/// A forall-whitespace span is a recursive whitespace prefix.
pub proof fn lemma_spaces_present_from_forall(bytes: Seq<u8>, index: int, cursor: int)
    requires
        0 <= index <= cursor <= bytes.len() as int,
        forall|k: int| index <= k < cursor ==> is_whitespace(#[trigger] bytes[k]),
    ensures
        crate::spec::spaces_present(bytes, index, cursor),
    decreases cursor - index,
{
    if cursor <= index {
    } else {
        lemma_spaces_present_from_forall(bytes, index, cursor - 1);
        assert(is_whitespace(bytes[cursor - 1]));
    }
}

/// Skipping a prefix of whitespace leaves `ws_run` unchanged.
pub proof fn lemma_ws_run_skip(bytes: Seq<u8>, index: int, cursor: int)
    requires
        0 <= index <= cursor <= bytes.len() as int,
        crate::spec::spaces_present(bytes, index, cursor),
    ensures
        crate::spec::ws_run(bytes, index) == crate::spec::ws_run(bytes, cursor),
    decreases cursor - index,
{
    if cursor <= index {
    } else {
        lemma_ws_run_skip(bytes, index, cursor - 1);
        assert(crate::spec::spaces_present(bytes, index, cursor - 1));
        assert(is_whitespace(bytes[cursor - 1]));
        assert(cursor - 1 < bytes.len() as int);
        assert(crate::spec::ws_run(bytes, cursor - 1) == crate::spec::ws_run(bytes, cursor));
    }
}

/// The whitespace-run scan returns `ws_run`.
pub proof fn lemma_ws_run_end(bytes: Seq<u8>, index: int, result: int)
    requires
        index <= bytes.len() as int,
        crate::spec::skip_whitespace_contract(bytes, index, result),
    ensures
        result == crate::spec::ws_run(bytes, index),
{
    assert(crate::spec::skip_ws_prefix(bytes, index, result));
    lemma_spaces_present_from_forall(bytes, index, result);
    lemma_ws_run_skip(bytes, index, result);
    if result < bytes.len() as int {
        assert(!is_whitespace(bytes[result]));
    }
    assert(crate::spec::ws_run(bytes, result) == result);
}

}
