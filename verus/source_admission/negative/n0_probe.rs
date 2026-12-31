//! Negative control N0: vacuity probe.

use vstd::{
    prelude::{int, nat, proof, verus},
    seq::Seq,
};

use crate::spec::{fold_model, ModelEvent};

verus! {

/// If the proof context were contradictory this assertion would pass; it
/// must fail for an arbitrary concrete trace.
pub proof fn vacuity_probe(events: Seq<ModelEvent>) {
    let _ = fold_model(events, 4);
    assert(false);
}

}
