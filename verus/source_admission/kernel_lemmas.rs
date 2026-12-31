//! Per-function consequences of the source-admission contracts.

use vstd::prelude::{int, nat, proof, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};

use crate::{
    kernel::{AdmissionExcess, ByteDomain, ReadEvent, ReaderState},
    spec::{
        admit_feature_contract,
        admit_normalized_contract,
        below_ceiling,
        read_transition_contract,
        saturated_successor,
        within_raw,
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
