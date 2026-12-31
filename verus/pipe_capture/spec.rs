//! Independent specifications for the pipe-capture retention kernel.
//!
//! The model deliberately uses mathematical `int` arithmetic and does not
//! mirror the kernel's branch expressions. The contract compares the kernel's
//! result with this model for every admissible state, limit, and read length.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};

use crate::kernel::{Retention, RetentionStep, Terminal};

verus! {

/// Mathematical room left in a state with the given limit.
pub open spec fn model_accepted(state: Retention, limit: usize, read_len: usize) -> int {
    let room: int = limit as int - state.retained_len as int;
    if read_len as int <= room { read_len as int } else { room }
}

/// Whether this step must record discarded bytes, independently of the flag.
pub open spec fn model_excess(state: Retention, limit: usize, read_len: usize) -> bool {
    read_len as int > limit as int - state.retained_len as int
}

/// The retained length the model predicts after one read.
pub open spec fn model_len(state: Retention, limit: usize, read_len: usize) -> int {
    state.retained_len as int + model_accepted(state, limit, read_len)
}

/// The completion predicate over the terminal reason and sticky discard flag.
pub open spec fn is_complete_model(end: Option<Terminal>, discarded_excess: bool) -> bool {
    match end {
        Some(Terminal::Eof) => !discarded_excess,
        Some(Terminal::ReadError) => false,
        Some(Terminal::Deadline) => false,
        None => false,
    }
}

/// Full contract for one retention step.
pub open spec fn retain_contract(
    state: Retention,
    limit: usize,
    read_len: usize,
    result: RetentionStep,
) -> bool {
    &&& state.retained_len as int <= limit as int
    &&& result.accepted as int == model_accepted(state, limit, read_len)
    &&& result.state.retained_len as int == model_len(state, limit, read_len)
    &&& result.state.retained_len as int <= limit as int
    &&& result.state.limit == limit
    &&& result.state.terminal == state.terminal
    &&& result.state.discarded_excess
        == (state.discarded_excess || model_excess(state, limit, read_len))
}

/// A state satisfies the invariant before a read.
pub open spec fn valid_state(state: Retention) -> bool {
    state.retained_len as int <= state.limit as int
}

}
