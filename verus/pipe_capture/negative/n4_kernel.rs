//! Seeded negative control N4: completion accepts the collection deadline.
use vstd::prelude::{int, verus, verus_spec};
pub use crate::real_kernel::{Retention, RetentionStep, Terminal};
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures result == crate::spec::is_complete_model(end, discarded_excess),
))]
pub fn is_complete(end: Option<Terminal>, discarded_excess: bool) -> bool {
    // FAULT N4: a stopped reader is treated as a finished stream.
    matches!(end, Some(Terminal::Eof | Terminal::Deadline)) && !discarded_excess
}
