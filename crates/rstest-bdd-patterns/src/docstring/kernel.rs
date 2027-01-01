//! Dependency-free arithmetic kernel for step-bounded ranges and splices.
//!
//! Everything in this module takes plain integers or primitive slices and has
//! no I/O, so the Verus proof root `verus/docstring_location/main.rs` imports
//! it by `#[path]` and verifies the same functions the crate ships.
//! Specifications are gated on `cfg(verus_keep_ghost)`, which ordinary builds
//! erase; the workspace's `unexpected_cfgs` configuration names that cfg.
//!
//! The kernel decides, without touching bytes:
//!
//! - the bounds of a step's DocString search range ([`range_bounds`]);
//! - whether deletion ranges are valid and sorted ([`ranges_disjoint`]);
//! - the output length of a splice that removes those ranges ([`spliced_len`]).
//!
//! Byte copying itself stays in the callers. None of these functions takes a
//! source text: [`ranges_disjoint`] checks only that the pairs are ordered
//! and not inverted, and [`spliced_len`] returns the source length minus the
//! removal total (or `None` when the total exceeds it). The postconditions
//! therefore do not establish that a caller's offsets lie inside a particular
//! source or on UTF-8 character boundaries. [`super::splice_removals`] keeps
//! those checks — range bounds against the source length, character
//! boundaries, and checked slices for the copies — beside these contracts.

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, proof, verus, verus_spec};
#[cfg(verus_keep_ghost)]
use vstd::view::View;

/// Clamp `value` to `limit` without overflowing.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        result as int == crate::spec::clamp_nat(value as int, limit as int),
))]
pub fn clamp_to(value: usize, limit: usize) -> usize { if value <= limit { value } else { limit } }

/// The AST-derived offsets bounding a step's DocString search range.
///
/// The tuple fields are, in order: the owning step's `span.end`, the next
/// step's `span.start` in the same sequence (or the source length when there
/// is none), the attached table's `span.start` (or the source length), and
/// the exclusive end of the owning container's span.
pub type StepBounds = (usize, usize, usize, usize);

/// The bounds of a step's DocString search range.
///
/// `source_len` is the length of the source actually parsed. The start is
/// `step_end` clamped to `source_len`. The end is the smallest of the
/// container limit, next-step start, table start and source length, raised
/// to at least the start when those are behind it, so the returned bounds
/// always satisfy `start <= end <= source_len`.
///
/// # Verification bridge
///
/// Verus proves this function's postcondition in
/// `verus/docstring_location/main.rs`.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        result.0 as int == crate::spec::clamp_nat(bounds.0 as int, source_len as int),
        result.0 as int <= result.1 as int,
        result.1 as int <= source_len as int,
        result.1 as int == crate::spec::range_end_nat(
            source_len as int,
            bounds.0 as int,
            bounds.1 as int,
            bounds.2 as int,
            bounds.3 as int,
        ),
))]
pub fn range_bounds(source_len: usize, bounds: StepBounds) -> (usize, usize) {
    let start = clamp_to(bounds.0, source_len);
    let mut end = clamp_to(bounds.3, source_len);
    let next_start = clamp_to(bounds.1, source_len);
    let table_start = clamp_to(bounds.2, source_len);
    end = end.min(next_start).min(table_start);
    if start > end {
        end = start;
    }
    (start, end)
}

/// Whether deletion ranges are valid and sorted.
///
/// A range is valid when `start <= end`; the list is sorted when each range
/// starts at or after the previous range's end, which makes the ranges
/// pairwise disjoint.
///
/// # Verification bridge
///
/// Verus proves that the result is true exactly when the ranges satisfy
/// [`crate::spec::disjoint_spec`] (`verus/docstring_location/main.rs`).
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        result == crate::spec::disjoint_spec(pairs@),
))]
pub fn ranges_disjoint(pairs: &[(usize, usize)]) -> bool {
    let mut index = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            index <= pairs.len(),
            forall|j: int| 0 <= j < index as int ==> #[trigger] pairs@[j].0 <= pairs@[j].1,
            forall|j: int| 0 <= j < (index as int) - 1
                ==> #[trigger] pairs@[j].1 <= pairs@[j + 1].0,
        decreases pairs.len() - index,
    ))]
    while index < pairs.len() {
        if !pair_starts_after_previous(pairs, index) {
            return false;
        }
        index += 1;
    }
    true
}

/// Whether the pair at `index` is valid and starts at or after the previous
/// pair's end.
///
/// The caller guarantees `index < pairs.len()`. Keeping the two checks in
/// separate predicates keeps the loop body flat; the ghost failure proof
/// lives beside each check.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => requires index < pairs.len(),
        ensures result == crate::spec::pair_starts_after_previous(pairs@, index as int),
))]
fn pair_starts_after_previous(pairs: &[(usize, usize)], index: usize) -> bool {
    #[expect(
        clippy::indexing_slicing,
        reason = "index is below pairs.len() by the caller's loop invariant"
    )]
    let (start, end) = pairs[index];
    if start > end {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(!crate::spec::disjoint_spec(pairs@));
        }
        return false;
    }
    if index == 0 {
        return true;
    }
    if !pair_does_not_overlap(pairs, index) {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(!crate::spec::disjoint_spec(pairs@));
        }
        return false;
    }
    true
}

/// Whether the pair at `index` starts at or after the previous pair's end.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => requires 0 < index < pairs.len(),
        ensures result == crate::spec::pair_does_not_overlap(pairs@, index as int),
))]
pub(super) fn pair_does_not_overlap(pairs: &[(usize, usize)], index: usize) -> bool {
    #[expect(
        clippy::indexing_slicing,
        reason = "index is below pairs.len() by the caller's loop invariant"
    )]
    let (start, _) = pairs[index];
    #[expect(
        clippy::indexing_slicing,
        reason = "index > 0 and below pairs.len(), so index - 1 is in bounds"
    )]
    let (_, previous_end) = pairs[index - 1];
    previous_end <= start
}

/// The output length of a splice that removes each `(start, end)` range from a
/// source of `source_len` bytes, or `None` when the removals exceed the
/// source.
///
/// A malformed inverted range contributes a zero-width removal, matching
/// `usize::saturating_sub`. The caller checks validity and sortedness first;
/// this function only guards the arithmetic so a malformed list can never
/// underflow or panic.
///
/// # Verification bridge
///
/// Verus proves that `Some(out)` means
/// `out == source_len - removed_total_spec(pairs)`, and `None` means the
/// removal total exceeds `source_len` (`verus/docstring_location/main.rs`).
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::spliced_contract(pairs@, source_len as int, result),
))]
pub fn spliced_len(source_len: usize, pairs: &[(usize, usize)]) -> Option<usize> {
    let mut remaining = source_len;
    let mut index = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            index <= pairs.len(),
            remaining as int
                == source_len as int - crate::spec::removed_prefix(pairs@, index as int),
        decreases pairs.len() - index,
    ))]
    while index < pairs.len() {
        #[expect(
            clippy::indexing_slicing,
            reason = "index is below pairs.len(), so the access is in bounds"
        )]
        let (start, end) = pairs[index];
        let width = end.saturating_sub(start);
        let Some(next) = remaining.checked_sub(width) else {
            #[cfg(verus_keep_ghost)]
            proof! {
                crate::spec::lemma_removed_prefix_step(pairs@, index as int);
                // The total is the prefix already removed plus this width plus
                // the remaining pairs' widths, all non-negative; so the total
                // exceeds the source.
                assert(crate::spec::removed_prefix(pairs@, (index as int) + 1)
                    == crate::spec::removed_prefix(pairs@, index as int)
                        + crate::spec::pair_width(pairs@[index as int]));
                assert(width as int == crate::spec::pair_width(pairs@[index as int]));
                crate::spec::lemma_removed_prefix_monotone(
                    pairs@,
                    (index as int) + 1,
                    pairs.len() as int,
                );
                assert(source_len as int - crate::spec::removed_prefix(pairs@, index as int)
                    < width as int);
                let pairs_view = pairs@;
                let removed_after: int = crate::spec::removed_prefix(pairs_view, (index as int) + 1);
                assert(removed_after > source_len as int);
                let removed_total: int = crate::spec::removed_total_spec(pairs_view);
                assert(removed_total > source_len as int);
            }
            return None;
        };
        remaining = next;
        index += 1;
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::spec::lemma_removed_prefix_step(pairs@, (index as int) - 1);
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(crate::spec::removed_prefix(pairs@, index as int)
            == crate::spec::removed_total_spec(pairs@));
    }
    Some(remaining)
}
