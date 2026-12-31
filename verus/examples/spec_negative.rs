//! Negative-control specification for the Examples row scanner, with one
//! seeded fault in `escaped_at`: the parity does not clear after an escaped byte, so an
//! even backslash run before a pipe is treated as escaped.
//!
//! [`escaped_at`] gives the parity of the backslash run before an offset: the
//! scanner's `escaped` flag equals it just before the byte is visited.
//! [`separators_prefix`] is a recursive reference definition of the separator
//! list the scan must hold after the first `i` bytes, [`separators_match`]
//! relates the recorded sequence to it, and [`scan_contract`] is the
//! postcondition on `scan_row`.
//!
//! `lemma_spans.rs` connects the separator list to the cell-span ordering the
//! scanner's `cell_spans` output satisfies. Malformed-row recovery in the
//! macro is deliberately outside these claims: it never constructs an AST.

use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, verus};

verus! {

/// Byte value of the pipe separator.
pub open spec fn pipe() -> nat { 124nat }

/// Byte value of the backslash escape introducer.
pub open spec fn backslash() -> nat { 92nat }

/// Whether `bytes[i]` is a backslash.
pub open spec fn is_backslash_at(bytes: Seq<u8>, i: int) -> bool {
    0 <= i < bytes.len() && bytes[i] as nat == backslash()
}

/// Whether `bytes[i]` is a pipe.
pub open spec fn is_pipe_at(bytes: Seq<u8>, i: int) -> bool {
    0 <= i < bytes.len() && bytes[i] as nat == pipe()
}

/// Parity of the backslash run that ends immediately before `i`.
///
/// A backslash directly before `i` toggles the parity of `i - 1`; any other
/// byte ends the run and leaves the parity false, because no escape was
/// pending. At offset 0 the parity is false.
pub open spec fn escaped_at(bytes: Seq<u8>, i: int) -> bool
    decreases i,
{
    if i <= 0 || i > bytes.len() {
        false
    } else if is_backslash_at(bytes, i - 1) {
        !escaped_at(bytes, i - 1)
    } else {
        // SEEDED FAULT: the parity does not clear when a non-backslash byte
        // follows an escape, so an even backslash run still escapes the pipe.
        escaped_at(bytes, i - 1)
    }
}

/// Convert a non-negative spec `int` offset to `usize`.
///
/// The `recommends` clause states the range the offset must satisfy for the
/// cast to preserve its value; [`lemma_to_usize`] discharges the conversion
/// when that range is known.
pub open spec fn to_usize(i: int) -> usize
    recommends 0 <= i <= usize::MAX as int,
{
    i as usize
}

/// The separator offsets the scan must hold after visiting the first `i`
/// bytes.
pub open spec fn separators_prefix(bytes: Seq<u8>, i: int) -> Seq<usize>
    decreases i,
{
    if i <= 0 {
        Seq::<usize>::empty()
    } else {
        let earlier = separators_prefix(bytes, i - 1);
        if is_pipe_at(bytes, i - 1) && !escaped_at(bytes, i - 1) {
            earlier.push(to_usize(i - 1))
        } else {
            earlier
        }
    }
}

/// Whether `recorded` equals the reference separator list for the first `i`
/// bytes.
pub open spec fn separators_match(bytes: Seq<u8>, i: int, recorded: Seq<usize>) -> bool {
    recorded == separators_prefix(bytes, i)
}

/// Separators recorded for the whole row.
pub open spec fn separators_of(bytes: Seq<u8>) -> Seq<usize> {
    separators_prefix(bytes, bytes.len() as int)
}

/// The scan's postcondition.
pub open spec fn scan_contract(row: Seq<u8>, recorded: Seq<usize>) -> bool {
    recorded == separators_of(row)
}

/// Whether `recorded` is strictly ascending.
pub open spec fn strictly_ascending(recorded: Seq<usize>) -> bool {
    forall|k: int| 0 <= k < recorded.len() - 1
        ==> (#[trigger] recorded[k] as int) < (recorded[k + 1] as int)
}

/// Whether every recorded offset lies within a row of `len` bytes.
pub open spec fn within_row(recorded: Seq<usize>, len: int) -> bool {
    forall|k: int| 0 <= k < recorded.len()
        ==> 0 <= (#[trigger] recorded[k] as int) < len
}

/// The `usize` cast in [`to_usize`] preserves its argument inside the
/// recommended range.
pub proof fn lemma_to_usize(i: int)
    requires
        0 <= i <= usize::MAX as int,
    ensures
        (to_usize(i) as int) == i,
{
}


/// Logical cell width under framing: one less than the separator count.
pub open spec fn cell_width_from(recorded: Seq<usize>) -> int {
    recorded.len() - 1
}

/// A sequence of `[start, end)` cell bounds is ordered and disjoint.
pub open spec fn ordered_spans(spans: Seq<(int, int)>) -> bool {
    forall|k: int| 0 <= k < spans.len()
        ==> #[trigger] spans[k].0 <= spans[k].1
            && (k + 1 < spans.len() ==> spans[k].1 <= #[trigger] spans[k + 1].0)
}

}
