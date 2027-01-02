//! Independent mathematical model and contracts for source admission.
//!
//! Raw lengths are mathematical naturals: the number of bytes observed from a
//! reader. A normalized feature length adds one iff the last byte is not a
//! line feed (or the input is empty). Raw limits are inclusive and normalized
//! ceilings are exclusive. An `AdmissionExcess` records the rejected length
//! (the observed length for in-memory admission, or the saturated successor of
//! the limit for raw excess found while reading a stream) and the limit that
//! rejected it.
//!
//! The stream-fold model reasons about event counts and EOF events, not byte
//! sequences: `ModelEvent::Positive` carries a count, not the bytes returned.
//! It therefore does not prove that `observe_reading` preserves observed byte
//! contents or that `read_source_with` refines the fold. Those properties are
//! recorded as outstanding claims in the ExecPlan and are covered by the
//! whole-buffer `proptest` oracle and boundary tests rather than by Verus.

use vstd::{
    prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub},
    seq::Seq,
};

use crate::kernel::{AdmissionExcess, ByteDomain, ReadEvent, ReaderState};

verus! {

/// Whether `raw_len` fits the inclusive raw limit.
pub open spec fn within_raw(raw_len: nat, raw_limit: nat) -> bool { raw_len <= raw_limit }

/// Mathematical normalized feature length: an empty input always gains the
/// synthetic line feed, whatever the supplied trailing-LF flag says.
pub open spec fn normalized_length(raw_len: nat, ends_with_lf: bool) -> int {
    if raw_len > 0 && ends_with_lf {
        raw_len as int
    } else {
        raw_len as int + 1int
    }
}

/// Whether `raw_len` is strictly below the exclusive normalized ceiling.
pub open spec fn below_ceiling(raw_len: nat, ends_with_lf: bool, ceiling: nat) -> bool {
    normalized_length(raw_len, ends_with_lf) < ceiling as int
}

/// `limit.saturating_add(1)` in mathematical integers.
pub open spec fn saturated_successor(limit: nat) -> int {
    if limit as int + 1int > usize::MAX as int { limit as int } else { limit as int + 1int }
}

/// Contract for `checked_add`.
pub open spec fn checked_add_contract(a: nat, b: nat, result: Option<usize>) -> bool {
    match result {
        None => a as int + b as int > usize::MAX as int,
        Some(sum) => sum as int == a as int + b as int && sum as int <= usize::MAX as int,
    }
}

/// Contract for `normalized_len`: the mathematical length when representable,
/// otherwise `None`.
pub open spec fn normalized_len_contract(
    raw_len: nat,
    ends_with_lf: bool,
    result: Option<usize>,
) -> bool {
    if normalized_length(raw_len, ends_with_lf) <= usize::MAX as int {
        result.is_some() && result.unwrap() as int == normalized_length(raw_len, ends_with_lf)
    } else {
        result.is_none()
    }
}

/// Contract for `first_rejected_len`: the smallest length exceeding an
/// inclusive limit, saturated at `usize::MAX`.
pub open spec fn first_rejected_contract(limit: nat, result: usize) -> bool {
    result as int == saturated_successor(limit)
}

/// A raw-domain admission rejection.
pub open spec fn is_raw_excess(excess: AdmissionExcess, raw_len: nat, raw_limit: nat) -> bool {
    excess.domain == ByteDomain::Raw
        && excess.len as int == raw_len as int
        && excess.limit as int == raw_limit as int
}

/// A normalized-domain admission rejection.
pub open spec fn is_normalized_excess(
    excess: AdmissionExcess,
    raw_len: nat,
    ends_with_lf: bool,
    ceiling: nat,
) -> bool {
    excess.domain == ByteDomain::Normalized
        && excess.limit as int == ceiling as int
        && (normalized_length(raw_len, ends_with_lf) > usize::MAX as int
            ==> excess.len as int == usize::MAX as int)
        && (normalized_length(raw_len, ends_with_lf) <= usize::MAX as int
            ==> excess.len as int == normalized_length(raw_len, ends_with_lf))
}

/// Contract for `admit_feature_len`.
pub open spec fn admit_feature_contract(
    raw_len: nat,
    ends_with_lf: bool,
    raw_limit: nat,
    max_normalized_len: Option<usize>,
    result: Option<AdmissionExcess>,
) -> bool {
    if !within_raw(raw_len, raw_limit) {
        match result {
            Some(excess) => is_raw_excess(excess, raw_len, raw_limit),
            None => false,
        }
    } else {
        match max_normalized_len {
            None => result.is_none(),
            Some(ceiling) => if below_ceiling(raw_len, ends_with_lf, ceiling as nat) {
                result.is_none()
            } else {
                match result {
                    Some(excess) => is_normalized_excess(
                        excess,
                        raw_len,
                        ends_with_lf,
                        ceiling as nat,
                    ),
                    None => false,
                }
            },
        }
    }
}

/// Contract for `admit_normalized_len`.
pub open spec fn admit_normalized_contract(
    raw_len: nat,
    ends_with_lf: bool,
    max_normalized_len: Option<usize>,
    result: Option<AdmissionExcess>,
) -> bool {
    admit_feature_contract(raw_len, ends_with_lf, raw_len, max_normalized_len, result)
}

/// Result contract for the end-of-stream transition.
pub open spec fn zero_transition_contract(
    raw_len: nat,
    raw_limit: nat,
    result: ReaderState,
) -> bool {
    if within_raw(raw_len, raw_limit) {
        result == (ReaderState::Complete {
            raw_len: raw_len as usize,
        })
    } else {
        match result {
            ReaderState::Rejected { len, limit, domain } => {
                domain == ByteDomain::Raw
                    && len as int == raw_len as int
                    && limit as int == raw_limit as int
            }
            _ => false,
        }
    }
}

/// Result contract for the positive-read transition.
pub open spec fn positive_transition_contract(
    raw_len: nat,
    count: nat,
    raw_limit: nat,
    result: ReaderState,
) -> bool {
    if raw_len as int + count as int > usize::MAX as int
        || raw_len as int + count as int > raw_limit as int
    {
        match result {
            ReaderState::Rejected { len, limit, domain } => {
                domain == ByteDomain::Raw
                    && limit as int == raw_limit as int
                    && len as int == saturated_successor(raw_limit)
            }
            _ => false,
        }
    } else {
        result == (ReaderState::Reading {
            raw_len: (raw_len as int + count as int) as usize,
        })
    }
}

/// Result contract for one read transition, composed from the two proved
/// per-event transitions.
pub open spec fn read_transition_contract(
    raw_len: nat,
    event: ReadEvent,
    raw_limit: nat,
    result: ReaderState,
) -> bool {
    match event {
        ReadEvent::Interrupted => result == (ReaderState::Reading { raw_len: raw_len as usize }),
        ReadEvent::Failed => result == ReaderState::IoFailed,
        ReadEvent::Zero => zero_transition_contract(raw_len, raw_limit, result),
        ReadEvent::Positive { count } => {
            positive_transition_contract(raw_len, count as nat, raw_limit, result)
        },
    }
}

/// One event in a model read sequence.
pub enum ModelEvent {
    /// A positive read of `count` bytes.
    Positive { count: usize },
    /// An observed zero-byte read (end of stream).
    Zero,
    /// An `Interrupted` read error.
    Interrupted,
    /// Any other `Read` failure.
    Failed,
}

/// Convert a model event to the kernel's event type.
pub open spec fn model_to_event(event: ModelEvent) -> ReadEvent {
    match event {
        ModelEvent::Positive { count } => ReadEvent::Positive { count },
        ModelEvent::Zero => ReadEvent::Zero,
        ModelEvent::Interrupted => ReadEvent::Interrupted,
        ModelEvent::Failed => ReadEvent::Failed,
    }
}

/// Bytes returned by a model event.
pub open spec fn event_bytes(event: ModelEvent) -> nat {
    match event {
        ModelEvent::Positive { count } => count as nat,
        _ => 0nat,
    }
}

/// Sum of bytes returned in `events[start .. n]`.
pub open spec fn observed_since(events: Seq<ModelEvent>, start: int, n: int) -> nat
    decreases n - start,
{
    if start >= n {
        0nat
    } else {
        event_bytes(events[start]) + observed_since(events, start + 1, n)
    }
}

/// Sum of bytes returned in the whole sequence.
pub open spec fn observed_total(events: Seq<ModelEvent>) -> nat {
    observed_since(events, 0, events.len() as int)
}

/// A trace is valid when every event except the last continues the loop
/// (positive read within the budget, or interrupted).
pub open spec fn valid_trace(events: Seq<ModelEvent>) -> bool {
    forall|i: int| 0 <= i < events.len() - 1
        ==> #[trigger] events[i] is Positive || events[i] is Interrupted
}

/// Model transition on one event.
pub open spec fn model_transition(
    raw_len: nat,
    event: ModelEvent,
    raw_limit: nat,
) -> ReaderState {
    match event {
        ModelEvent::Interrupted => ReaderState::Reading { raw_len: raw_len as usize },
        ModelEvent::Failed => ReaderState::IoFailed,
        ModelEvent::Zero => if within_raw(raw_len, raw_limit) {
            ReaderState::Complete { raw_len: raw_len as usize }
        } else {
            ReaderState::Rejected {
                len: raw_len as usize,
                limit: raw_limit as usize,
                domain: ByteDomain::Raw,
            }
        },
        ModelEvent::Positive { count } => {
            if raw_len + count as nat <= raw_limit {
                ReaderState::Reading { raw_len: (raw_len + count as nat) as usize }
            } else {
                ReaderState::Rejected {
                    len: saturated_successor(raw_limit) as usize,
                    limit: raw_limit as usize,
                    domain: ByteDomain::Raw,
                }
            }
        },
    }
}

/// Fold the trace starting at `start` with `raw_len` bytes already accepted.
pub open spec fn fold_from(
    events: Seq<ModelEvent>,
    start: int,
    raw_len: nat,
    raw_limit: nat,
) -> ReaderState
    decreases events.len() - start,
{
    if start >= events.len() {
        ReaderState::Reading { raw_len: raw_len as usize }
    } else {
        match model_transition(raw_len, events[start], raw_limit) {
            ReaderState::Reading { raw_len: next } => {
                fold_from(events, start + 1, next as nat, raw_limit)
            }
            other => other,
        }
    }
}

/// Fold all events from zero accepted bytes.
pub open spec fn fold_model(events: Seq<ModelEvent>, raw_limit: nat) -> ReaderState {
    fold_from(events, 0, 0, raw_limit)
}

/// Properties promised by the model fold when the reader observes a valid
/// trace: a completed source accounts for exactly the observed byte count
/// within the raw limit and ends in a zero-byte read; any rejection is a
/// raw-domain rejection; an unfinished reading state has accepted only the
/// observed byte count within the limit. Byte contents are not modelled.
pub open spec fn fold_contract(
    events: Seq<ModelEvent>,
    raw_limit: nat,
    state: ReaderState,
) -> bool {
    match state {
        ReaderState::Complete { raw_len } => {
            &&& raw_len as nat == observed_total(events)
            &&& raw_len as nat <= raw_limit
            &&& events.len() > 0
            &&& events.last() is Zero
        }
        ReaderState::Rejected { domain, .. } => domain == ByteDomain::Raw,
        ReaderState::Reading { raw_len } => {
            raw_len as nat == observed_total(events) && raw_len as nat <= raw_limit
        }
        ReaderState::IoFailed => true,
    }
}

}
