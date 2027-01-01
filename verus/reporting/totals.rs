//! Cumulative `JUnit` totals over a finite sequence of records.
//!
//! The totals are defined over [`crate::spec::counts_of`] so that the proof
//! lemmas and a negative control's faulty table both drive the same recursive
//! definitions.

use vstd::prelude::{nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::spec::{ReportStatus, counts_of};

verus! {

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


/// Appending one record adds its contribution to the test total.
pub proof fn total_tests_push(s: Seq<ReportStatus>, x: ReportStatus)
    ensures
        total_tests(s.push(x)) == total_tests(s) + counts_of(x).tests,
{
    let t = s.push(x);
    assert(t.len() == s.len() + 1);
    assert(t.len() > 0);
    assert(t.subrange(0, t.len() - 1) =~= s);
    assert(t[t.len() - 1] == x);
}

/// Appending one record adds its contribution to the skipped total.
pub proof fn total_skipped_push(s: Seq<ReportStatus>, x: ReportStatus)
    ensures
        total_skipped(s.push(x)) == total_skipped(s) + counts_of(x).skipped,
{
    let t = s.push(x);
    assert(t.len() == s.len() + 1);
    assert(t.len() > 0);
    assert(t.subrange(0, t.len() - 1) =~= s);
    assert(t[t.len() - 1] == x);
}

/// Appending one record adds its contribution to the failure total.
pub proof fn total_failures_push(s: Seq<ReportStatus>, x: ReportStatus)
    ensures
        total_failures(s.push(x)) == total_failures(s) + counts_of(x).failures,
{
    let t = s.push(x);
    assert(t.len() == s.len() + 1);
    assert(t.len() > 0);
    assert(t.subrange(0, t.len() - 1) =~= s);
    assert(t[t.len() - 1] == x);
}

} // verus!
