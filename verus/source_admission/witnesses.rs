//! Concrete witnesses showing the admission contracts are satisfiable and
//! meaningful.

use vstd::{
    prelude::{proof, verus, SpecAdd, SpecEq, SpecOrd, SpecSub},
    seq::Seq,
};

use crate::{
    kernel::{AdmissionExcess, ByteDomain, ReaderState},
    spec::{fold_contract, fold_model, valid_trace, ModelEvent},
};

verus! {

/// A zero-read witness completes with an empty observed input.
pub proof fn witness_empty_completion() {
    reveal_with_fuel(crate::spec::fold_from, 4);
    let events = Seq::<ModelEvent>::empty().push(ModelEvent::Zero);
    let final_state = ReaderState::Complete { raw_len: 0 };
    assert(valid_trace(events));
    assert(fold_model(events, 4) == final_state);
    crate::model_lemmas::lemma_completed_fold(events, 4, final_state);
    assert(fold_contract(events, 4, final_state));
}

/// A positive read followed by EOF completes with exactly those bytes.
pub proof fn witness_positive_then_completion() {
    reveal_with_fuel(crate::spec::fold_from, 4);
    let events = Seq::<ModelEvent>::empty()
        .push(ModelEvent::Positive { count: 3 })
        .push(ModelEvent::Zero);
    let final_state = ReaderState::Complete { raw_len: 3 };
    assert(valid_trace(events));
    assert(fold_model(events, 4) == final_state);
    crate::model_lemmas::lemma_completed_fold(events, 4, final_state);
    assert(fold_contract(events, 4, final_state));
}

/// One byte over the raw limit rejects and never completes.
pub proof fn witness_excess_rejected() {
    reveal_with_fuel(crate::spec::fold_from, 4);
    let events = Seq::<ModelEvent>::empty().push(ModelEvent::Positive { count: 5 });
    let final_state = ReaderState::Rejected {
        len: 5,
        limit: 4,
        domain: ByteDomain::Raw,
    };
    assert(valid_trace(events));
    assert(fold_model(events, 4) == final_state);
    assert(final_state !is Complete);
    assert(fold_contract(events, 4, final_state));
}

/// Interrupted reads neither complete nor extend the accepted count.
pub proof fn witness_interrupted_preserves() {
    reveal_with_fuel(crate::spec::fold_from, 4);
    let events = Seq::<ModelEvent>::empty()
        .push(ModelEvent::Interrupted)
        .push(ModelEvent::Positive { count: 2 })
        .push(ModelEvent::Zero);
    let final_state = ReaderState::Complete { raw_len: 2 };
    assert(valid_trace(events));
    assert(fold_model(events, 4) == final_state);
    crate::model_lemmas::lemma_completed_fold(events, 4, final_state);
}

/// The exclusive normalized ceiling rejects equality, while one below admits.
pub proof fn witness_ceiling_boundary() {
    assert(crate::spec::below_ceiling(3, false, 5));
    assert(!crate::spec::below_ceiling(4, true, 4));
    assert(crate::spec::within_raw(4, 4));
    let excess = AdmissionExcess { len: 4, limit: 4, domain: ByteDomain::Normalized };
    assert(crate::spec::is_normalized_excess(excess, 4, true, 4));
}

}
