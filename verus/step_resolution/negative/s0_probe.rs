//! Seeded negative control S0: vacuity probe.
//!
//! The probe assumes the resolution contract holds, then asserts `false`. It
//! would verify only if `is_resolution_of` were contradictory; the concrete
//! models in `witnesses.rs` show it is satisfiable, so the assertion fails.

use vstd::prelude::verus;
use vstd::seq::Seq;

use crate::resolution::{CandidateRank, CandidateResolution};
use crate::order_lemmas::lemma_rank_ge_refl;
use crate::spec::is_resolution_of;

verus! {

/// Verifies only if `is_resolution_of` is contradictory, which it is not.
proof fn vacuity_probe(rows: Seq<CandidateRank>, row: CandidateRank, resolution: CandidateResolution)
    requires
        is_resolution_of(rows, resolution),
{
    lemma_rank_ge_refl(row);
    assert(false);
}

}
