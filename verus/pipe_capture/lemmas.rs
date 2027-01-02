//! Lemma consequences of the verified retention contract.
//!
//! `retain` uses the independent `retain_contract`, which already states the
//! limit, exact-prefix arithmetic, sticky discard, and terminal preservation.
//! These lemmas name the consequences the collector and tests rely on.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};

use crate::kernel::{Retention, RetentionStep, Terminal};
use crate::spec::{is_complete_model, model_accepted, model_excess, model_len, retain_contract};

verus! {

/// A retention step never exceeds its limit.
pub proof fn lemma_retained_le_limit(
    state: Retention,
    limit: usize,
    read_len: usize,
    result: RetentionStep,
)
    requires
        state.retained_len as int <= limit as int,
        retain_contract(state, limit, read_len, result),
    ensures
        result.state.retained_len as int <= limit as int,
{
}

/// A retention step agrees with the independent accepted and length models.
pub proof fn lemma_retain_matches_model(
    state: Retention,
    limit: usize,
    read_len: usize,
    result: RetentionStep,
)
    requires
        state.retained_len as int <= limit as int,
        retain_contract(state, limit, read_len, result),
    ensures
        result.accepted as int == model_accepted(state, limit, read_len),
        result.state.retained_len as int == model_len(state, limit, read_len),
{
}

/// An exact-cap read is not excess and preserves the sticky flag.
pub proof fn lemma_exact_cap_is_not_excess(
    state: Retention,
    limit: usize,
    read_len: usize,
    result: RetentionStep,
)
    requires
        state.retained_len as int <= limit as int,
        read_len as int == limit as int - state.retained_len as int,
        retain_contract(state, limit, read_len, result),
    ensures
        !model_excess(state, limit, read_len),
        result.accepted as int == read_len as int,
        result.state.discarded_excess == state.discarded_excess,
{
}

/// Once excess has been discarded, a later step keeps the flag set.
pub proof fn lemma_discard_stays_set(
    state: Retention,
    limit: usize,
    read_len: usize,
    result: RetentionStep,
)
    requires
        state.retained_len as int <= limit as int,
        state.discarded_excess,
        retain_contract(state, limit, read_len, result),
    ensures
        result.state.discarded_excess,
{
}

/// Completion requires EOF and no discarded excess.
pub proof fn lemma_complete_requires_eof_without_discard(
    end: Option<Terminal>,
    discarded_excess: bool,
)
    ensures
        is_complete_model(end, discarded_excess) ==> matches!(end, Some(Terminal::Eof))
            && !discarded_excess,
{
}

}
