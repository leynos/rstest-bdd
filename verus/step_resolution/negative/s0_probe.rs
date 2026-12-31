//! Seeded negative control S0: vacuity probe.
//!
//! If the proof context were contradictory, this probe would verify. It uses
//! the order lemmas and the resolution contract on an arbitrary row sequence
//! and then asserts `false`.

use vstd::prelude::verus;
use vstd::seq::Seq;

use crate::resolution::{CandidateRank, CandidateResolution};
use crate::order_lemmas::lemma_rank_ge_refl;
use crate::spec::is_resolution_of;

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe(rows: Seq<CandidateRank>, row: CandidateRank, resolution: CandidateResolution) {
    lemma_rank_ge_refl(row);
    let _ = is_resolution_of(rows, resolution);
    assert(false);
}

}
