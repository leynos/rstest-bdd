//! Seeded negative control N3: retention forgets a previously set discard flag.
use vstd::prelude::{int, verus, verus_spec, SpecOrd, SpecSub};
pub use crate::real_kernel::{Retention, RetentionStep, Terminal};
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => requires state.retained_len as int <= limit as int,
    ensures crate::spec::retain_contract(state, limit, read_len, result),
))]
pub fn retain(state: Retention, limit: usize, read_len: usize) -> RetentionStep {
    let room = if state.retained_len >= limit { 0 } else { limit - state.retained_len };
    let accepted = if read_len > room { room } else { read_len };
    RetentionStep {
        accepted,
        state: Retention {
            limit,
            retained_len: state.retained_len + accepted,
            // FAULT N3: only the current read is remembered, not prior excess.
            discarded_excess: read_len > accepted,
            terminal: state.terminal,
        },
    }
}
