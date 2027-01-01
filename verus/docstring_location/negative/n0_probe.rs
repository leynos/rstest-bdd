//! Seeded negative control N0: vacuity probe.

use vstd::prelude::{int, verus};
use vstd::seq::Seq;

use crate::spec;

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe(pairs: Seq<(usize, usize)>) {
    crate::spec::lemma_removed_prefix_monotone(pairs, 0, pairs.len() as int);
    assert(spec::removed_prefix(pairs, 0) == 0);
    assert(false);
}

}
