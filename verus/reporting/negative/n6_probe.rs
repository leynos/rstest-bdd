//! Seeded negative control N6: vacuity probe.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};

use crate::lemmas::total_tests_equals_length;
use crate::spec::ReportStatus;
use crate::totals::total_tests;

verus! {

/// If the proof context were contradictory, this vacuity probe would pass.
proof fn vacuity_probe() {
    let suite = seq![ReportStatus::Passed, ReportStatus::Failed];
    total_tests_equals_length(suite);
    assert(total_tests(suite) == 2);
    assert(false);
}

}
