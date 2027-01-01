//! Count-and-EOF stream-fold theorem for source admission.
//!
//! The fold models a bounded reader as a sequence of observed read events, each
//! carrying only a byte count. A valid trace is one where every event except
//! the last continues the loop (a positive read within budget or `Interrupted`);
//! the final event decides the outcome. Under that premise, a completed fold
//! accounts for exactly the observed byte count, stays within the raw limit,
//! and ends in an observed zero-byte read. The theorem does not prove byte
//! preservation, `read_source_with` refinement, UTF-8 decoding, or normalized
//! checks; the standard-library `Read` contract and source stability at the
//! zero-byte observation are trusted premises, and the ExecPlan records the
//! remaining claim and its compensating evidence.

use vstd::{
    prelude::{int, nat, proof, verus, SpecAdd, SpecEq, SpecOrd, SpecSub},
    seq::Seq,
};

use crate::{
    kernel::{ByteDomain, ReaderState},
    spec::{
        event_bytes,
        fold_contract,
        fold_from,
        fold_model,
        model_to_event,
        model_transition,
        observed_since,
        observed_total,
        read_transition_contract,
        valid_trace,
    },
};

verus! {


/// The model transition satisfies the kernel transition contract.
pub proof fn lemma_model_transition_contract(
    raw_len: nat,
    event: crate::spec::ModelEvent,
    raw_limit: nat,
    next: ReaderState,
)
    requires
        raw_len <= usize::MAX as nat,
        raw_limit <= usize::MAX as nat,
        next == model_transition(raw_len, event, raw_limit),
    ensures
        read_transition_contract(raw_len, model_to_event(event), raw_limit, next),
{
}

/// Folding a valid trace from `start` produces an outcome governed by the
/// trace's observed bytes and limit.
pub proof fn lemma_fold_from(
    events: Seq<crate::spec::ModelEvent>,
    start: int,
    raw_len: nat,
    raw_limit: nat,
    state: ReaderState,
)
    requires
        0 <= start <= events.len(),
        valid_trace(events),
        raw_len <= raw_limit,
        raw_limit <= usize::MAX as nat,
        state == fold_from(events, start, raw_len, raw_limit),
    ensures
        match state {
            ReaderState::Reading { raw_len: next } => {
                next as nat == raw_len + observed_since(events, start, events.len() as int)
                    && next as nat <= raw_limit
            }
            ReaderState::Complete { raw_len: next } => {
                events.len() > start
                    && events[events.len() - 1] is Zero
                    && next as nat == raw_len + observed_since(events, start, events.len() as int)
                    && next as nat <= raw_limit
            }
            ReaderState::Rejected { domain, .. } => domain == ByteDomain::Raw,
            ReaderState::IoFailed => true,
        },
    decreases events.len() - start,
{
    if start >= events.len() {
        assert(observed_since(events, start, events.len() as int) == 0);
        return;
    }
    let event = events[start];
    let next = model_transition(raw_len, event, raw_limit);
    lemma_model_transition_contract(raw_len, event, raw_limit, next);
    match next {
        ReaderState::Reading { raw_len: next_len } => {
            lemma_fold_from(events, start + 1, next_len as nat, raw_limit, state);
            assert(observed_since(events, start, events.len() as int)
                == event_bytes(event)
                    + observed_since(events, start + 1, events.len() as int));
            assert(next_len as nat == raw_len + event_bytes(event));
        }
        ReaderState::Complete { raw_len: next_len } => {
            assert(state == next);
            assert(start < events.len());
            // A completion is only produced by a zero event. Because the
            // trace is valid, every event before the last is Positive or
            // Interrupted, so the zero event must be the last event.
            if start + 1 < events.len() {
                assert(event is Positive || event is Interrupted);
                assert(false);
            }
            assert(start + 1 == events.len());
            assert(events[events.len() - 1] == event);
            assert(event is Zero);
            assert(observed_since(events, start, events.len() as int)
                == event_bytes(event)
                    + observed_since(events, start + 1, events.len() as int));
            assert(observed_since(events, start + 1, events.len() as int) == 0nat);
            assert(next_len as nat == raw_len);
        }
        ReaderState::Rejected { domain, .. } => {
            assert(state == next);
            assert(domain == ByteDomain::Raw);
        }
        ReaderState::IoFailed => {
            assert(state == next);
        }
    }
}

/// A completed fold accounts for exactly the observed byte count, within the
/// raw limit, and ends in an observed zero-byte read.
pub proof fn lemma_completed_fold(
    events: Seq<crate::spec::ModelEvent>,
    raw_limit: nat,
    final_state: ReaderState,
)
    requires
        valid_trace(events),
        raw_limit <= usize::MAX as nat,
        fold_model(events, raw_limit) == final_state,
    ensures
        fold_contract(events, raw_limit, final_state),
{
    lemma_fold_from(events, 0, 0, raw_limit, final_state);
    assert(observed_total(events) == observed_since(events, 0, events.len() as int));
}

}
