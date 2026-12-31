//! Seeded negative control N7: faulty count table.
//!
//! A forced skip is counted with no failure, so the table disagrees with the
//! documentation and the forced-skip lemma fails at its assertion.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};

pub use crate::real_spec::{Counts, ReportStatus};

verus! {

/// Seeded fault N7: a forced skip contributes no failure.
pub open spec fn counts_of(status: ReportStatus) -> Counts {
    match status {
        ReportStatus::Passed => Counts { tests: 1, skipped: 0, failures: 0 },
        ReportStatus::Skipped { forced: _ } => Counts { tests: 1, skipped: 1, failures: 0 },
        ReportStatus::Failed => Counts { tests: 1, skipped: 0, failures: 1 },
    }
}

/// The real table says a forced skip contributes a failure.
pub proof fn seeded_fault_lemma() {
    assert(counts_of(ReportStatus::Skipped { forced: true }).failures == 1);
}

}
