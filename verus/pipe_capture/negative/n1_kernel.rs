//! Seeded negative control N1: completion ignores terminal reason.
use vstd::prelude::{int, verus, verus_spec};
pub use crate::real_kernel::{Retention, RetentionStep, Terminal};
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures result == crate::spec::is_complete_model(end, discarded_excess),
))]
pub fn is_complete(end: Option<Terminal>, discarded_excess: bool) -> bool {
    // FAULT N1: a read error is treated like EOF when nothing was discarded.
    matches!(end, Some(Terminal::Eof | Terminal::ReadError)) && !discarded_excess
}
