//! Per-function consequences of the source-admission contracts.

use vstd::prelude::{int, nat, proof, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};

use crate::{
    kernel::{AdmissionExcess, ByteDomain, ReadEvent, ReaderState},
    spec::{
        admit_feature_contract,
        admit_normalized_contract,
        below_ceiling,
        positive_transition_contract,
        read_transition_contract,
        saturated_successor,
        within_raw,
        zero_transition_contract,
    },
};

verus! {

/// An admitted feature source is within the inclusive raw limit and, when a
/// ceiling is configured, strictly below the exclusive normalized ceiling.
pub proof fn lemma_admit_feature_sound(
    raw_len: nat,
    ends_with_lf: bool,
    raw_limit: nat,
    max_normalized_len: Option<usize>,
    result: Option<AdmissionExcess>,
)
    requires
        admit_feature_contract(
            raw_len,
            ends_with_lf,
            raw_limit,
            max_normalized_len,
            result,
        ),
    ensures
        result.is_none() ==> within_raw(raw_len, raw_limit),
        result.is_none() && max_normalized_len.is_some() ==> {
            let ceiling = max_normalized_len.unwrap();
            below_ceiling(raw_len, ends_with_lf, ceiling as nat)
        },
        result.is_some() && !within_raw(raw_len, raw_limit) ==> {
            let excess = result.unwrap();
            excess.domain == ByteDomain::Raw
                && excess.len as int == raw_len as int
                && excess.limit as int == raw_limit as int
        },
        result.is_some() && within_raw(raw_len, raw_limit) && max_normalized_len.is_some()
            ==> result.unwrap().domain == ByteDomain::Normalized,
{
}

/// A normalized-ceiling admission is sound without changing the raw bound.
pub proof fn lemma_admit_normalized_sound(
    raw_len: nat,
    ends_with_lf: bool,
    max_normalized_len: Option<usize>,
    result: Option<AdmissionExcess>,
)
    requires
        admit_normalized_contract(raw_len, ends_with_lf, max_normalized_len, result),
    ensures
        result.is_none() ==> match max_normalized_len {
            Some(ceiling) => below_ceiling(raw_len, ends_with_lf, ceiling as nat),
            None => true,
        },
        result.is_some() ==> result.unwrap().domain == ByteDomain::Normalized,
        result.is_some() ==> match max_normalized_len {
            Some(ceiling) => !below_ceiling(raw_len, ends_with_lf, ceiling as nat),
            None => false,
        },
{
    lemma_admit_feature_sound(raw_len, ends_with_lf, raw_len, max_normalized_len, result);
}

/// The proved end-of-stream transition matches its contract.
pub proof fn lemma_zero_transition_contract(
    raw_len: nat,
    raw_limit: nat,
    result: ReaderState,
)
    requires
        zero_transition_contract(raw_len, raw_limit, result),
    ensures
        (raw_len <= raw_limit) ==> result == (ReaderState::Complete {
            raw_len: raw_len as usize,
        }),
        (raw_len > raw_limit) ==> match result {
            ReaderState::Rejected { len, limit, domain } => {
                domain == ByteDomain::Raw
                    && len as int == raw_len as int
                    && limit as int == raw_limit as int
            }
            _ => false,
        },
{
}

/// The proved positive-read transition matches its contract.
pub proof fn lemma_positive_transition_contract(
    raw_len: nat,
    count: nat,
    raw_limit: nat,
    result: ReaderState,
)
    requires
        positive_transition_contract(raw_len, count, raw_limit, result),
    ensures
        (raw_len as int + count as int > usize::MAX as int
            || raw_len as int + count as int > raw_limit as int) ==> match result {
            ReaderState::Rejected { len, limit, domain } => {
                domain == ByteDomain::Raw
                    && limit as int == raw_limit as int
                    && len as int == saturated_successor(raw_limit)
            }
            _ => false,
        },
        !(raw_len as int + count as int > usize::MAX as int
            || raw_len as int + count as int > raw_limit as int) ==> result == (ReaderState::Reading {
            raw_len: (raw_len as int + count as int) as usize,
        }),
{
}

/// The composite transition contract is the disjunction of the two proved
/// per-event transitions; callers case-split on the event.
pub proof fn lemma_read_transition_cases(
    raw_len: nat,
    event: ReadEvent,
    raw_limit: nat,
    result: ReaderState,
)
    requires
        read_transition_contract(raw_len, event, raw_limit, result),
    ensures
        match event {
            ReadEvent::Zero => zero_transition_contract(raw_len, raw_limit, result),
            ReadEvent::Positive { count } => positive_transition_contract(
                raw_len,
                count as nat,
                raw_limit,
                result,
            ),
            ReadEvent::Interrupted | ReadEvent::Failed => true,
        },
{
}

/// Only a zero-byte read completes; a positive read either extends within the
/// raw budget or rejects in the raw domain; Interrupted preserves the prefix
/// without completing.
pub proof fn lemma_transition_outcomes(
    raw_len: nat,
    event: ReadEvent,
    raw_limit: nat,
    result: ReaderState,
)
    requires
        raw_len <= usize::MAX as nat,
        raw_limit <= usize::MAX as nat,
        read_transition_contract(raw_len, event, raw_limit, result),
    ensures
        event is Zero && result is Complete ==> raw_len <= raw_limit,
        event is Positive ==> match result {
            ReaderState::Reading { raw_len: next } => {
                next as int == raw_len as int + event->count as int
                    && next as int <= raw_limit as int
            }
            ReaderState::Rejected { len, limit, domain } => {
                domain == ByteDomain::Raw
                    && limit as int == raw_limit as int
                    && len as int == saturated_successor(raw_limit)
                    && raw_len as int + event->count as int > raw_limit as int
            }
            _ => false,
        },
        event is Interrupted ==> result == (ReaderState::Reading { raw_len: raw_len as usize }),
{
}

}
