//! Seeded negative control N0: asserts false after using the kernel contract.
use vstd::prelude::verus;
verus! {
/// If the proof context were contradictory this probe would pass.
proof fn vacuity_probe(state: crate::kernel::Retention, limit: usize, read_len: usize) {
    crate::lemmas::lemma_complete_requires_eof_without_discard(Some(crate::kernel::Terminal::Eof), false);
    assert(false);
}
}
