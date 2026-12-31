//! Lemmas for the Scenario Outline ordered-splice kernel.
//!
//! The lemmas here discharge the obligations the production kernel's loop
//! invariants name: the reference boundary shift after `split_at`, the
//! step and tail composition of the emitted byte sequence, the well-formed
//! reference facts reachable from the start, and the length identity that
//! equates the emitted bytes with the accepted checked length.

use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, verus};
use vstd::string::StringSliceAdditionalSpecFns;
use vstd::utf8::{
    encode_utf8, encode_utf8_concat, is_char_boundary, is_char_boundary_iff_not_is_continuation_byte,
    is_char_boundary_start_end_of_seq, is_continuation_byte, valid_utf8, valid_utf8_split,
};
use vstd::view::View;

use crate::kernel::OutlinePlaceholder;
use crate::spec::{
    accepted_len, cell_bytes, cell_len, full_out, inserted_bytes, prefix_len, prefix_out,
    refs_ok_upto, replaced_bytes, tail_start, total_after, wf_from,
};

verus! {


pub proof fn lemma_boundary_shift(bytes: Seq<u8>, a: int, b: int)
    requires
        valid_utf8(bytes), 0 <= a <= b <= bytes.len(),
        is_char_boundary(bytes, a), is_char_boundary(bytes, b),
    ensures
        is_char_boundary(bytes[a..], b - a),
        is_char_boundary(bytes[a..], 0),
        is_char_boundary(bytes[a..], bytes[a..].len() as int),
{
    broadcast use vstd::utf8::is_char_boundary_iff_not_is_continuation_byte;
    valid_utf8_split(bytes, a);
    is_char_boundary_start_end_of_seq(bytes[a..]);
    if 0 <= b - a < bytes[a..].len() {
        assert(bytes[a..][b - a] == bytes[b]);
        assert(!is_continuation_byte(bytes[b]));
    }
}

pub proof fn lemma_finish(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
    cursor: int,
    out_chars: Seq<char>,
    tail_chars: Seq<char>,
    base: Seq<char>,
    k: int,
)
    requires
        k == refs.len(),
        cursor == if refs.len() == 0 { 0int } else { refs[refs.len() - 1].range.end as int },
        0 <= cursor <= template.len(),
        encode_utf8(out_chars) == encode_utf8(base) + prefix_out(template, refs, cells, k),
        encode_utf8(tail_chars) == template.subrange(cursor, template.len() as int),
    ensures
        encode_utf8(out_chars + tail_chars) == encode_utf8(base) + full_out(template, refs, cells),
{
    assert(full_out(template, refs, cells)
        =~= prefix_out(template, refs, cells, refs.len() as int)
            + template.subrange(cursor, template.len() as int));
    encode_utf8_concat(out_chars, tail_chars);
}

pub proof fn lemma_after_push(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
    cursor: int,
    k: int,
    before: Seq<char>,
    gap: Seq<char>,
    cell: Seq<char>,
    base: Seq<char>,
)
    requires
        0 <= k < refs.len(),
        cursor == if k == 0 { 0int } else { refs[k - 1].range.end as int },
        encode_utf8(before) == encode_utf8(base) + prefix_out(template, refs, cells, k),
        encode_utf8(gap) == template.subrange(cursor, refs[k].range.start as int),
        cell == cells[refs[k].header_index as int]@,
    ensures
        encode_utf8(before + gap + cell) == encode_utf8(base) + prefix_out(template, refs, cells, k + 1),
{
    lemma_push_step(template, refs, cells, cursor, k, before, gap, cell, base);
}

pub proof fn lemma_push_step(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
    cursor: int,
    k: int,
    out_chars: Seq<char>,
    gap: Seq<char>,
    cell: Seq<char>,
    base_chars: Seq<char>,
)
    requires
        0 <= k < refs.len(),
        cursor == if k == 0 { 0int } else { refs[k - 1].range.end as int },
        encode_utf8(gap) == template.subrange(cursor, refs[k].range.start as int),
        cell == cells[refs[k].header_index as int]@,
        encode_utf8(out_chars) == encode_utf8(base_chars) + prefix_out(template, refs, cells, k),
    ensures
        encode_utf8(out_chars + gap + cell) == encode_utf8(base_chars) + prefix_out(template, refs, cells, k + 1),
{
    let prev: int = cursor;
    assert(prefix_out(template, refs, cells, k + 1)
        =~= prefix_out(template, refs, cells, k)
            + template.subrange(prev, refs[k].range.start as int)
            + cell_bytes(cells, refs[k].header_index));
    encode_utf8_concat(out_chars, gap);
    encode_utf8_concat(out_chars + gap, cell);
    assert(encode_utf8(cell) == cell_bytes(cells, refs[k].header_index));
}

/// A well-formed reference's header index selects one of the row's cells.
pub proof fn lemma_header_in_bounds(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    columns: int,
    k: int,
    prev: int,
    cells_len: int,
)
    requires
        wf_from(template, refs, columns, k, prev),
        k < refs.len(),
        cells_len == columns,
    ensures
        (refs[k].header_index as int) < cells_len,
{
    lemma_wf_unfold(template, refs, columns, k, prev);
}

pub proof fn lemma_wf_unfold(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, columns: int, k: int, prev: int)
    requires wf_from(template, refs, columns, k, prev), k < refs.len(),
    ensures
        (refs[k].header_index as int) < columns,
        prev <= refs[k].range.start as int,
        refs[k].range.start as int <= refs[k].range.end as int,
        refs[k].range.end as int <= template.len(),
        is_char_boundary(template, refs[k].range.start as int),
        is_char_boundary(template, refs[k].range.end as int),
        wf_from(template, refs, columns, k + 1, refs[k].range.end as int),
{
    lemma_wf_boundary_check(template, refs, columns, k, prev);
}

pub proof fn lemma_wf_boundary_check(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, columns: int, k: int, prev: int)
    requires wf_from(template, refs, columns, k, prev), k < refs.len(),
    ensures
        (refs[k].header_index as int) < columns,
        prev <= refs[k].range.start as int,
        refs[k].range.start as int <= refs[k].range.end as int,
        refs[k].range.end as int <= template.len(),
        is_char_boundary(template, refs[k].range.start as int),
        is_char_boundary(template, refs[k].range.end as int),
        wf_from(template, refs, columns, k + 1, refs[k].range.end as int),
{
}

pub proof fn lemma_wf_boundary(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, columns: int, k: int, prev: int)
    requires wf_from(template, refs, columns, k, prev),
    ensures 0 <= prev <= template.len(), is_char_boundary(template, prev),
    decreases refs.len() - k,
{
    if k < refs.len() {
        lemma_wf_boundary(template, refs, columns, k + 1, refs[k].range.end as int);
    }
}

pub proof fn lemma_wf_from_reach(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, columns: int, k: int)
    requires
        wf_from(template, refs, columns, 0, 0),
        0 <= k <= refs.len(),
    ensures
        wf_from(template, refs, columns, k, tail_start(refs, k)),
        0 <= tail_start(refs, k) <= template.len(),
        is_char_boundary(template, tail_start(refs, k)),
    decreases k,
{
    if k == 0 {
    } else {
        lemma_wf_from_reach(template, refs, columns, k - 1);
        assert(wf_from(template, refs, columns, k - 1, tail_start(refs, k - 1)));
        lemma_wf_from_facts(template, refs, columns, k - 1, tail_start(refs, k - 1));
        assert(tail_start(refs, k) == refs[k - 1].range.end as int);
        assert(wf_from(template, refs, columns, k, refs[k - 1].range.end as int));
    }
}

pub proof fn lemma_wf_from_facts(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, columns: int, k: int, prev: int)
    requires
        wf_from(template, refs, columns, k, prev),
        0 <= k < refs.len(),
    ensures
        (refs[k].header_index as int) < columns,
        prev <= (refs[k].range.start as int),
        (refs[k].range.start as int) <= (refs[k].range.end as int),
        (refs[k].range.end as int) <= template.len(),
        is_char_boundary(template, refs[k].range.start as int),
        is_char_boundary(template, refs[k].range.end as int),
        wf_from(template, refs, columns, k + 1, refs[k].range.end as int),
{
}

pub proof fn lemma_prefix_out_len(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, cells: Seq<String>, k: int)
    requires 0 <= k <= refs.len(), refs_ok_upto(template, refs, k),
    ensures prefix_out(template, refs, cells, k).len() as int == prefix_len(refs, cells, k),
    decreases k,
{
    if k <= 0 {
    } else {
        let prev: int = if k == 1 { 0int } else { refs[k - 2].range.end as int };
        lemma_prefix_out_len(template, refs, cells, k - 1);
        assert(prefix_out(template, refs, cells, k)
            =~= prefix_out(template, refs, cells, k - 1)
                + template.subrange(prev, refs[k - 1].range.start as int)
                + cell_bytes(cells, refs[k - 1].header_index));
        assert(0 <= prev <= refs[k - 1].range.start as int <= template.len());
        assert(template.subrange(prev, refs[k - 1].range.start as int).len() as int
            == refs[k - 1].range.start as int - prev);
        assert(prefix_out(template, refs, cells, k).len() as int
            == prefix_out(template, refs, cells, k - 1).len() as int
                + (refs[k - 1].range.start as int - prev)
                + cell_len(cells, refs[k - 1].header_index));
        assert(prefix_len(refs, cells, k)
            == prefix_len(refs, cells, k - 1)
                + (refs[k - 1].range.start as int - prev)
                + cell_len(cells, refs[k - 1].header_index));
    }
}

pub proof fn lemma_prefix_len_accepted(refs: Seq<OutlinePlaceholder>, cells: Seq<String>, k: int)
    requires
        0 <= k <= refs.len(),
        forall|j: int| 0 <= j < k ==> 0 <= (#[trigger] refs[j].range.start as int) <= (refs[j].range.end as int),
        forall|j: int| 1 <= j < k ==> (#[trigger] refs[j - 1].range.end as int) <= (refs[j].range.start as int),
    ensures
        prefix_len(refs, cells, k)
            == tail_start(refs, k) - replaced_bytes(refs, k) + inserted_bytes(refs, cells, k),
    decreases k,
{
    if k <= 0 {
    } else {
        let prev: int = if k == 1 { 0int } else { refs[k - 2].range.end as int };
        lemma_prefix_len_accepted(refs, cells, k - 1);
        assert(prev == tail_start(refs, k - 1));
        assert(refs[k - 1].range.start as int <= refs[k - 1].range.end as int);
        assert(prev <= refs[k - 1].range.start as int);
        assert(prefix_len(refs, cells, k)
            == prefix_len(refs, cells, k - 1)
                + (refs[k - 1].range.start as int - prev)
                + cell_len(cells, refs[k - 1].header_index));
        assert(replaced_bytes(refs, k)
            == replaced_bytes(refs, k - 1)
                + (refs[k - 1].range.end as int - refs[k - 1].range.start as int));
        assert(inserted_bytes(refs, cells, k)
            == inserted_bytes(refs, cells, k - 1) + cell_len(cells, refs[k - 1].header_index));
        assert(tail_start(refs, k) == refs[k - 1].range.end as int);
        assert(prev - replaced_bytes(refs, k - 1) + inserted_bytes(refs, cells, k - 1)
            + (refs[k - 1].range.start as int - prev)
            + cell_len(cells, refs[k - 1].header_index)
            == refs[k - 1].range.end as int
                - (replaced_bytes(refs, k - 1)
                    + (refs[k - 1].range.end as int - refs[k - 1].range.start as int))
                + (inserted_bytes(refs, cells, k - 1) + cell_len(cells, refs[k - 1].header_index)));
    }
}

pub proof fn lemma_wf_from_ordered(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, columns: int, k: int, prev: int, n: int)
    requires
        wf_from(template, refs, columns, k, prev),
        0 <= k <= n <= refs.len(),
    ensures
        forall|j: int| k <= j < n ==> 0 <= (#[trigger] refs[j].range.start as int) <= (refs[j].range.end as int) <= template.len(),
        forall|j: int| k < j < n ==> (#[trigger] refs[j - 1].range.end as int) <= (refs[j].range.start as int),
        (k < n ==> prev <= (refs[k].range.start as int)),
    decreases n - k,
{
    if k < n {
        lemma_wf_from_facts(template, refs, columns, k, prev);
        lemma_wf_from_ordered(template, refs, columns, k + 1, refs[k].range.end as int, n);
    }
}

pub proof fn lemma_wf_from_to_ok(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, columns: int, n: int)
    requires wf_from(template, refs, columns, 0, 0), 0 <= n <= refs.len(),
    ensures
        refs_ok_upto(template, refs, n),
        forall|j: int| 0 <= j < n ==> 0 <= (#[trigger] refs[j].range.start as int) <= (refs[j].range.end as int),
        forall|j: int| 1 <= j < n ==> (#[trigger] refs[j - 1].range.end as int) <= (refs[j].range.start as int),
{
    lemma_wf_from_ordered(template, refs, columns, 0, 0, n);
}

pub proof fn lemma_full_out_len(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, cells: Seq<String>)
    requires wf_from(template, refs, cells.len() as int, 0, 0),
    ensures full_out(template, refs, cells).len() as int == accepted_len(template, refs, cells),
{
    lemma_wf_from_to_ok(template, refs, cells.len() as int, refs.len() as int);
    lemma_prefix_out_len(template, refs, cells, refs.len() as int);
    lemma_prefix_len_accepted(refs, cells, refs.len() as int);
    lemma_wf_from_reach(template, refs, cells.len() as int, refs.len() as int);
    let last: int = refs.len() as int;
    let cursor: int = tail_start(refs, last);
    assert(full_out(template, refs, cells)
        =~= prefix_out(template, refs, cells, last) + template.subrange(cursor, template.len() as int));
    assert(template.subrange(cursor, template.len() as int).len() as int == template.len() as int - cursor);
    assert(prefix_out(template, refs, cells, last).len() as int
        == cursor - replaced_bytes(refs, last) + inserted_bytes(refs, cells, last));
    assert(cursor - replaced_bytes(refs, last) + inserted_bytes(refs, cells, last)
        + (template.len() as int - cursor)
        == template.len() as int - replaced_bytes(refs, last) + inserted_bytes(refs, cells, last));
    assert(full_out(template, refs, cells).len() as int
        == prefix_out(template, refs, cells, last).len() as int
            + template.subrange(cursor, template.len() as int).len() as int);
}


}
