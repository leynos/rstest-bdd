//! Seeded negative control N7: faulty count table.
//!
//! A forced skip is counted with no skip, so the table disagrees with the
//! documentation. The real lemmas and totals in `lemmas.rs` and `totals.rs`
//! are compiled against this table and must fail at their own postconditions.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};

pub use crate::real_spec::ReportStatus;

verus! {

/// Seeded fault N7: a forced skip contributes no skip, while an ordinary skip
/// keeps its count so exactly one table lemma is violated.
pub open spec fn counts_of(status: ReportStatus) -> crate::real_spec::Counts {
    match status {
        ReportStatus::Passed => crate::real_spec::Counts { tests: 1, skipped: 0, failures: 0 },
        ReportStatus::Skipped { forced } => {
            if forced {
                crate::real_spec::Counts { tests: 1, skipped: 0, failures: 1 }
            } else {
                crate::real_spec::Counts { tests: 1, skipped: 1, failures: 0 }
            }
        }
        ReportStatus::Failed => crate::real_spec::Counts { tests: 1, skipped: 0, failures: 1 },
    }
}

}
