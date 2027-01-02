//! Non-vacuity witnesses for the reporting sequence-total theorem.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};

use crate::lemmas::{
    failure_is_not_pass,
    forced_skip_counts_in_all_three,
    no_failures_without_a_failure,
    total_failures_at_most_length,
    total_skipped_at_most_length,
    total_tests_equals_length,
};
use crate::spec::{ReportStatus, counts_of};
use crate::totals::{
    total_failures,
    total_failures_push,
    total_skipped,
    total_skipped_push,
    total_tests,
    total_tests_push,
};

verus! {

/// The empty suite contributes to none of the totals.
proof fn witness_empty_suite() {
    assert(total_tests(Seq::<ReportStatus>::empty()) == 0) by (compute);
    assert(total_skipped(Seq::<ReportStatus>::empty()) == 0) by (compute);
    assert(total_failures(Seq::<ReportStatus>::empty()) == 0) by (compute);
}

/// A three-record suite totals three tests, one skip and two failures.
///
/// The suite is a pass, a forced skip and a failure: the forced skip
/// contributes `(1, 1, 1)` and the failure `(1, 0, 1)`, so the exact totals are
/// three tests, one skip and two failures. The assertions pin the exact values
/// rather than only the length bounds, so a totals definition that changed a
/// contribution is caught here as well as by the lemmas.
proof fn witness_three_record_suite() {
    let first = Seq::<ReportStatus>::empty().push(ReportStatus::Passed);
    total_tests_push(Seq::empty(), ReportStatus::Passed);
    total_skipped_push(Seq::empty(), ReportStatus::Passed);
    total_failures_push(Seq::empty(), ReportStatus::Passed);
    let second = first.push(ReportStatus::Skipped { forced: true });
    total_tests_push(first, ReportStatus::Skipped { forced: true });
    total_skipped_push(first, ReportStatus::Skipped { forced: true });
    total_failures_push(first, ReportStatus::Skipped { forced: true });
    let suite = second.push(ReportStatus::Failed);
    total_tests_push(second, ReportStatus::Failed);
    total_skipped_push(second, ReportStatus::Failed);
    total_failures_push(second, ReportStatus::Failed);
    assert(suite =~= seq![
        ReportStatus::Passed,
        ReportStatus::Skipped { forced: true },
        ReportStatus::Failed,
    ]);
    total_tests_equals_length(suite);
    total_skipped_at_most_length(suite);
    total_failures_at_most_length(suite);
    // The length lemmas only bound the totals; the push lemmas evaluated above
    // give the exact contributions: the forced skip contributes `(1, 1, 1)` and
    // the failure `(1, 0, 1)`, so the suite totals three tests, one skip and
    // two failures.
    assert(total_tests(suite) == 3);
    assert(total_skipped(suite) == 1);
    assert(total_failures(suite) == 2);
}

/// The theorems instantiate on concrete suites.
proof fn witness_theorems() {
    let suite = seq![
        ReportStatus::Passed,
        ReportStatus::Skipped { forced: false },
        ReportStatus::Failed,
    ];
    total_tests_equals_length(suite);
    total_skipped_at_most_length(suite);
    total_failures_at_most_length(suite);
    no_failures_without_a_failure(seq![
        ReportStatus::Passed,
        ReportStatus::Skipped { forced: false },
    ]);
}

/// The table rows hold on their concrete statuses.
proof fn witness_table_rows() {
    failure_is_not_pass();
    forced_skip_counts_in_all_three();
    assert(counts_of(ReportStatus::Passed).tests == 1);
    assert(counts_of(ReportStatus::Failed).failures == 1);
}

}
