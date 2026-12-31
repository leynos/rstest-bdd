//! Concrete instantiations of the kernel contracts.
//!
//! These exercise the independently restated specification functions on
//! representative inputs with `compute`, so a silently weakened spec would
//! still be witnessed on concrete cases.

use vstd::prelude::{SpecOrd, int, verus};
use vstd::seq::seq;

use crate::spec;

verus! {

/// A range with a table and next step both ahead of the container limit.
proof fn witness_range_bounds() {
    assert(spec::clamp_nat(10, 100) == 10) by (compute);
    assert(spec::range_end_nat(100, 10, 40, 60, 80) == 40) by (compute);
}

/// A range whose container limit lies behind the step end: the end is raised
/// to the start, giving an empty range inside the source.
proof fn witness_range_bounds_empty() {
    assert(spec::clamp_nat(50, 100) == 50) by (compute);
    assert(spec::range_end_nat(100, 50, 100, 100, 20) == 50) by (compute);
}

/// A step end past the source length is clamped to the source length.
proof fn witness_range_bounds_clamped() {
    assert(spec::clamp_nat(90, 30) == 30) by (compute);
    assert(spec::range_end_nat(30, 90, 30, 30, 30) == 30) by (compute);
}

/// Two sorted disjoint deletions reduce the length by their widths.
proof fn witness_spliced_len() {
    assert(spec::removed_total_spec(seq![(4usize, 6usize), (10usize, 12usize)]) == 4) by (compute);
    assert(spec::spliced_contract(seq![(4usize, 6usize), (10usize, 12usize)], 20, Some(16)))
        by (compute);
}

/// Overlapping removals that exceed the source report `None`.
proof fn witness_spliced_len_none() {
    assert(spec::removed_total_spec(seq![(0usize, 15usize), (10usize, 20usize)]) == 25)
        by (compute);
    assert(spec::spliced_contract(seq![(0usize, 15usize), (10usize, 20usize)], 20, None))
        by (compute);
}

/// An inverted range fails the validity predicate at its own index.
proof fn witness_inverted_range_rejected() {
    assert(!spec::pair_starts_after_previous(seq![(5usize, 3usize)], 0)) by (compute);
    // A malformed inverted range contributes zero width to the length
    // contract; the validity predicate, not the length, rejects it.
    assert(spec::pair_width((5usize, 3usize)) == 0) by (compute);
    assert(spec::spliced_contract(seq![(5usize, 3usize)], 10, Some(10))) by (compute);
}

/// An overlapping pair fails the non-overlap predicate at the later index.
proof fn witness_overlap_rejected() {
    assert(!spec::pair_does_not_overlap(seq![(0usize, 10usize), (5usize, 12usize)], 1))
        by (compute);
    assert(!spec::pair_starts_after_previous(seq![(0usize, 10usize), (5usize, 12usize)], 1))
        by (compute);
}

/// Sorted disjoint ranges satisfy the validity predicate element-wise.
///
/// The universal quantifiers inside `disjoint_spec` are witnessed on a
/// two-pair sequence by instantiating them at both indices, which avoids
/// `compute` over a quantified predicate.
proof fn witness_ranges_disjoint() {
    let good = seq![(4usize, 6usize), (10usize, 12usize)];
    assert(good[0].0 <= good[0].1);
    assert(good[1].0 <= good[1].1);
    assert(good[0].1 <= good[1].0);
    assert(spec::disjoint_spec(good));
}

}
