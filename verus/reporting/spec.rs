//! Status classes and the `JUnit` count table.
//!
//! The model is a finite status set. Each record contributes a triple
//! `(tests, skipped, failures)` according to its status: a pass contributes
//! `(1, 0, 0)`, an ordinary skip `(1, 1, 0)`, a forced skip `(1, 1, 1)`, and a
//! failure `(1, 0, 1)`. A suite total is the sum over its records.
//!
//! The totals live in [`crate::totals`] and the proofs in
//! [`crate::lemmas`], so a negative control can compile the *real* totals and
//! theorems against a deliberately faulty [`counts_of`] table. The
//! correspondence between this table and the Rust implementation is checked by
//! `crates/rstest-bdd/tests/reporting_reporter.rs` and the Kani harness in
//! `crates/rstest-bdd/src/reporting/conversion/kani.rs`.
//!
//! # Model integers and the `usize` writer
//!
//! The totals are mathematical `nat` values. The Rust writer
//! (`crates/rstest-bdd/src/reporting/junit.rs`) accumulates `usize` values over
//! a realizable slice length, where the length is at most `usize::MAX`. Each
//! record contributes at most one to each total, so a total is bounded by the
//! slice length and cannot overflow `usize`; the property test
//! `junit_suite_totals_sum_per_record_counts` checks the actual writer for
//! generated suites of 0 to 5 records.

use vstd::prelude::{nat, verus};

verus! {

/// The reporting status of one scenario record.
#[derive(PartialEq, Eq)]
pub enum ReportStatus {
    /// The run passed.
    Passed,
    /// The run skipped; `forced` records whether policy turns it into a failure.
    Skipped { forced: bool },
    /// The run failed.
    Failed,
}

/// The `JUnit` contribution of one record.
#[derive(PartialEq, Eq)]
pub struct Counts {
    /// Tests contributed.
    pub tests: nat,
    /// Skipped tests contributed.
    pub skipped: nat,
    /// Failures contributed.
    pub failures: nat,
}

/// The documented contribution table.
pub open spec fn counts_of(status: ReportStatus) -> Counts {
    match status {
        ReportStatus::Passed => Counts { tests: 1, skipped: 0, failures: 0 },
        ReportStatus::Skipped { forced } => {
            if forced {
                Counts { tests: 1, skipped: 1, failures: 1 }
            } else {
                Counts { tests: 1, skipped: 1, failures: 0 }
            }
        }
        ReportStatus::Failed => Counts { tests: 1, skipped: 0, failures: 1 },
    }
}

} // verus!
