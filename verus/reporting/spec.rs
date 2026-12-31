//! Status classes, the `JUnit` count table, and the sequence-total theorem.
//!
//! The model is a finite status set. Each record contributes a triple
//! `(tests, skipped, failures)` according to its status: a pass contributes
//! `(1, 0, 0)`, an ordinary skip `(1, 1, 0)`, a forced skip `(1, 1, 1)`, and a
//! failure `(1, 0, 1)`. A suite total is the sum over its records.
//!
//! # What is proved
//!
//! - `counts_total`: every status has a well-formed contribution.
//! - `failure_is_not_pass` and `forced_skip_counts_in_all_three`: the two
//!   distinctive rows of the table.
//! - `total_tests_equals_length`, `total_skipped_at_most_length`,
//!   `total_failures_at_most_length`: the totals are bounded by the suite
//!   length for every finite sequence.
//! - `no_failures_without_a_failure`: a suite with no failed or forced record
//!   reports zero failures.
//!
//! These are the unbounded sequence laws finite tests cannot exhaust. The
//! correspondence between this table and the Rust implementation is checked by
//! `crates/rstest-bdd/tests/reporting_reporter.rs` and the Kani harness in
//! `crates/rstest-bdd/src/reporting/conversion/kani.rs`.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub, Structural};
use vstd::seq::Seq;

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

/// Cumulative test count over `s`.
pub open spec fn total_tests(s: Seq<ReportStatus>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        total_tests(s.subrange(0, s.len() - 1)) + counts_of(s[s.len() - 1]).tests
    }
}

/// Cumulative skipped count over `s`.
pub open spec fn total_skipped(s: Seq<ReportStatus>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        total_skipped(s.subrange(0, s.len() - 1)) + counts_of(s[s.len() - 1]).skipped
    }
}

/// Cumulative failure count over `s`.
pub open spec fn total_failures(s: Seq<ReportStatus>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        total_failures(s.subrange(0, s.len() - 1)) + counts_of(s[s.len() - 1]).failures
    }
}

/// Every status contributes exactly one test and at most one skip and failure.
pub proof fn counts_total(status: ReportStatus)
    ensures
        counts_of(status).tests == 1,
        counts_of(status).skipped <= 1,
        counts_of(status).failures <= 1,
{
}

/// A failure never counts as a pass, and a permissible skip never counts as
/// a failure.
pub proof fn failure_is_not_pass()
    ensures
        counts_of(ReportStatus::Failed).failures == 1,
        counts_of(ReportStatus::Failed).skipped == 0,
        counts_of(ReportStatus::Passed).failures == 0,
        counts_of(ReportStatus::Passed).skipped == 0,
        counts_of(ReportStatus::Skipped { forced: false }).failures == 0,
        counts_of(ReportStatus::Skipped { forced: true }).failures == 1,
{
}

/// A forced skip counts in every total.
pub proof fn forced_skip_counts_in_all_three()
    ensures
        counts_of(ReportStatus::Skipped { forced: true }).tests == 1,
        counts_of(ReportStatus::Skipped { forced: true }).skipped == 1,
        counts_of(ReportStatus::Skipped { forced: true }).failures == 1,
{
}

/// The test total is the suite length, for any finite sequence.
pub proof fn total_tests_equals_length(s: Seq<ReportStatus>)
    ensures
        total_tests(s) == s.len() as nat,
    decreases s.len(),
{
    if s.len() == 0 {
    } else {
        let n = s.len();
        total_tests_equals_length(s.subrange(0, n - 1));
        assert(s.subrange(0, n - 1).len() == n - 1);
        assert(counts_of(s[n - 1]).tests == 1);
    }
}

/// The skipped total never exceeds the suite length.
pub proof fn total_skipped_at_most_length(s: Seq<ReportStatus>)
    ensures
        total_skipped(s) <= s.len() as nat,
    decreases s.len(),
{
    if s.len() == 0 {
    } else {
        let n = s.len();
        total_skipped_at_most_length(s.subrange(0, n - 1));
        assert(s.subrange(0, n - 1).len() == n - 1);
        assert(counts_of(s[n - 1]).skipped <= 1);
    }
}

/// The failure total never exceeds the suite length.
pub proof fn total_failures_at_most_length(s: Seq<ReportStatus>)
    ensures
        total_failures(s) <= s.len() as nat,
    decreases s.len(),
{
    if s.len() == 0 {
    } else {
        let n = s.len();
        total_failures_at_most_length(s.subrange(0, n - 1));
        assert(s.subrange(0, n - 1).len() == n - 1);
        assert(counts_of(s[n - 1]).failures <= 1);
    }
}

/// A suite whose records all contribute no failure reports zero failures.
pub proof fn no_failures_without_a_failure(s: Seq<ReportStatus>)
    requires
        forall |i: int|
            0 <= i < s.len() ==> #[trigger] counts_of(#[trigger] s[i]).failures == 0,
    ensures
        total_failures(s) == 0,
    decreases s.len(),
{
    if s.len() > 0 {
        let n = s.len();
        let prefix = s.subrange(0, n - 1);
        assert(prefix.len() == n - 1);
        no_failures_without_a_failure(prefix);
        assert(counts_of(s[n - 1]).failures == 0);
    }
}

} // verus!
