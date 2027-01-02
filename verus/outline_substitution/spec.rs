//! Specifications for the Scenario Outline ordered-splice kernel.
//!
//! [`wf_from`] is the structural invariant of the matcher's output: the
//! template is valid UTF-8, each reference range is in bounds, on character
//! boundaries, and ordered after the previous reference's end, and each
//! header index names one of the block's declared columns.
//!
//! [`prefix_out`] and [`full_out`] are the reference model of the ordered
//! splice: the template sliced into the gaps between the references, each
//! original gap copied exactly once and in order, and each reference replaced
//! by the encoded characters of its owning cell. Every gap and cell is read
//! from the original template or the row, never from the output, so inserted
//! material is never revisited.
//!
//! [`total_after`] and [`accepted_len`] are the accepted sizes: the template
//! length minus the replaced tokens plus the inserted cells. [`emits`] is the
//! kernel postcondition: the encoded emitted text equals [`full_out`] and its
//! byte length equals [`accepted_len`].

use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, verus};
use vstd::string::StringSliceAdditionalSpecFns;
use vstd::utf8::{encode_utf8, is_char_boundary, valid_utf8};
use vstd::view::View;

use crate::kernel::OutlinePlaceholder;

verus! {

/// The encoded characters of `cells[index]`.
///
/// The matrix is a `Seq<String>` because the executable kernel borrows a
/// `&[String]` and the view of that slice is a `Seq<String>`.
pub open spec fn cell_bytes(cells: Seq<String>, index: usize) -> Seq<u8> {
    encode_utf8(cells[index as int]@)
}

/// The byte length of `cells[index]`.
pub open spec fn cell_len(cells: Seq<String>, index: usize) -> int {
    cell_bytes(cells, index).len() as int
}

/// The structural invariant of `refs` from reference `k` onwards, given that
/// the previous reference ended at `prev`.
///
/// The recursion threads `prev` through the reference list so each step sees
/// the end of the reference before it; [`well_formed`] starts it at `0`.
pub open spec fn wf_from(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    columns: int,
    k: int,
    prev: int,
) -> bool
    decreases refs.len() - k,
{
    &&& valid_utf8(template)
    &&& is_char_boundary(template, 0)
    &&& 0 <= prev <= template.len()
    &&& is_char_boundary(template, prev)
    &&& (k < refs.len() ==> {
            &&& (refs[k].header_index as int) < columns
            &&& prev <= refs[k].range.start as int
            &&& refs[k].range.start as int <= refs[k].range.end as int
            &&& refs[k].range.end as int <= template.len()
            &&& is_char_boundary(template, refs[k].range.start as int)
            &&& is_char_boundary(template, refs[k].range.end as int)
            &&& wf_from(template, refs, columns, k + 1, refs[k].range.end as int)
        })
}

/// Whether the template and references are well formed for a row of `columns`
/// cells.
pub open spec fn well_formed(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    columns: int,
) -> bool {
    wf_from(template, refs, columns, 0, 0)
}

/// The cursor position after the first `k` references: the end of reference
/// `k - 1`, or `0` for an empty prefix.
pub open spec fn tail_start(refs: Seq<OutlinePlaceholder>, k: int) -> int {
    if k == 0 { 0int } else { refs[k - 1].range.end as int }
}

/// The byte sequence emitted for the first `k` references and the gaps
/// preceding each of them.
pub open spec fn prefix_out(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
    k: int,
) -> Seq<u8>
    decreases k,
{
    if k <= 0 {
        Seq::empty()
    } else {
        let prev: int = if k == 1 { 0int } else { refs[k - 2].range.end as int };
        prefix_out(template, refs, cells, k - 1)
            + template.subrange(prev, refs[k - 1].range.start as int)
            + cell_bytes(cells, refs[k - 1].header_index)
    }
}

/// The complete byte sequence the ordered splice emits.
pub open spec fn full_out(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
) -> Seq<u8> {
    prefix_out(template, refs, cells, refs.len() as int)
        + template.subrange(
            if refs.len() == 0 { 0int } else { refs[refs.len() - 1].range.end as int },
            template.len() as int,
        )
}

/// The bytes removed by the first `k` references.
pub open spec fn replaced_bytes(refs: Seq<OutlinePlaceholder>, k: int) -> int
    decreases k,
{
    if k <= 0 {
        0int
    } else {
        replaced_bytes(refs, k - 1)
            + (refs[k - 1].range.end as int - refs[k - 1].range.start as int)
    }
}

/// The bytes inserted by the first `k` references.
pub open spec fn inserted_bytes(
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
    k: int,
) -> int
    decreases k,
{
    if k <= 0 {
        0int
    } else {
        inserted_bytes(refs, cells, k - 1) + cell_len(cells, refs[k - 1].header_index)
    }
}

/// The accepted emitted length after the first `k` references: template
/// length minus replaced tokens plus inserted cells.
pub open spec fn total_after(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
    k: int,
) -> int {
    template.len() as int - replaced_bytes(refs, k) + inserted_bytes(refs, cells, k)
}

/// The accepted emitted length of the whole render.
pub open spec fn accepted_len(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
) -> int {
    total_after(template, refs, cells, refs.len() as int)
}

/// The byte length of [`prefix_out`] for the first `k` references.
pub open spec fn prefix_len(refs: Seq<OutlinePlaceholder>, cells: Seq<String>, k: int) -> int
    decreases k,
{
    if k <= 0 {
        0int
    } else {
        let prev: int = if k == 1 { 0int } else { refs[k - 2].range.end as int };
        prefix_len(refs, cells, k - 1)
            + (refs[k - 1].range.start as int - prev)
            + cell_len(cells, refs[k - 1].header_index)
    }
}

/// The range and ordering facts of the first `k` references needed by the
/// length model.
pub open spec fn refs_ok_upto(template: Seq<u8>, refs: Seq<OutlinePlaceholder>, k: int) -> bool {
    &&& forall|j: int|
        0 <= j < k
            ==> 0 <= (#[trigger] refs[j].range.start as int)
                <= (refs[j].range.end as int) <= template.len()
    &&& forall|j: int|
        1 <= j < k ==> (#[trigger] refs[j - 1].range.end as int) <= (refs[j].range.start as int)
}

/// The kernel postcondition for an accepted row.
pub open spec fn emits(
    template: Seq<u8>,
    refs: Seq<OutlinePlaceholder>,
    cells: Seq<String>,
    out: Seq<char>,
) -> bool {
    &&& encode_utf8(out) == full_out(template, refs, cells)
    &&& encode_utf8(out).len() as int == accepted_len(template, refs, cells)
}

}
