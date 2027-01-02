//! Seeded negative control N0: vacuity probe.

use vstd::prelude::{int, proof, verus, SpecOrd};
use vstd::seq::Seq;

use crate::kernel::PlaceholderScan;
use crate::spec::scan_contract;

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe(bytes: Seq<u8>, start: int, result: PlaceholderScan) {
    if start >= 0 && start < bytes.len() as int && bytes[start] == b'{'
        && scan_contract(bytes, start, result)
    {
        assert(start < bytes.len() as int);
        assert(false);
    }
}

}
