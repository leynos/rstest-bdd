//! The unbounded sequence laws and table lemmas.
//!
//! Every proof reads the totals in [`crate::totals`] and the table in
//! [`crate::spec`], so compiling this file against a mutated table makes the
//! real theorem fail at its own postcondition rather than at a copied one.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::spec::{ReportStatus, counts_of};
use crate::totals::{total_failures, total_skipped, total_tests};

verus! {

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
