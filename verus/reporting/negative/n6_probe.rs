//! Seeded negative control N6: vacuity probe.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};

use crate::spec::{ReportStatus, total_tests, total_tests_equals_length};

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe() {
    let suite = seq![ReportStatus::Passed, ReportStatus::Failed];
    total_tests_equals_length(suite);
    assert(total_tests(suite) == 2);
    assert(false);
}

}
