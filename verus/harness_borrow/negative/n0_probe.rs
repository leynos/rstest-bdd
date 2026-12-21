//! Seeded negative control N0: vacuity probe.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::kernel::HarnessAccess;
use crate::model_lemmas::lemma_run_characterization;
use crate::neutrality_lemmas::{
    lemma_harness_only_compatible, lemma_insert_none_prefix_compatible,
};

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe(rs: Seq<Option<HarnessAccess>>) {
    lemma_run_characterization(rs);
    lemma_harness_only_compatible(rs);
    lemma_insert_none_prefix_compatible(rs, 0, 0);
    assert(false);
}

}
