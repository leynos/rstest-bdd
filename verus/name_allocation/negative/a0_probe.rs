//! Seeded negative control A0: vacuity probe.

use vstd::{
    prelude::{Seq, Set, old, proof, verus},
    seq,
};

use crate::spec::{
    candidate,
    least_free_suffix,
    lemma_candidate_same_2,
    lemma_least_free_suffix_is_some,
};

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe() {
    let used = Set::<Seq<char>>::empty();
    let stem = seq!['s', 'a', 'm', 'e'];
    lemma_least_free_suffix_is_some(used, stem, 2usize, 2usize, 9usize);
    assert(least_free_suffix(used, stem, 2usize, 9usize) == Some(2usize));
    assert(false);
}

}
