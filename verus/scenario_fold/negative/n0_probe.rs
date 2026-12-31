//! Seeded negative control N0: vacuity probe over the fold model.

use vstd::prelude::{int, verus};
use vstd::seq::Seq;

use crate::model_lemmas::lemma_driver_first_terminal;
use crate::spec::StepKind;

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe(plan: Seq<StepKind>) {
    lemma_driver_first_terminal(plan);
    assert(false);
}

}
