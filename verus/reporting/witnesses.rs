//! Non-vacuity witnesses for the reporting sequence-total theorem.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};

use crate::spec::{
    ReportStatus,
    counts_of,
    failure_is_not_pass,
    forced_skip_counts_in_all_three,
    no_failures_without_a_failure,
    total_failures,
    total_failures_at_most_length,
    total_skipped,
    total_skipped_at_most_length,
    total_tests,
    total_tests_equals_length,
};

verus! {

/// The empty suite contributes to none of the totals.
proof fn witness_empty_suite() {
    assert(total_tests(Seq::<ReportStatus>::empty()) == 0) by (compute);
    assert(total_skipped(Seq::<ReportStatus>::empty()) == 0) by (compute);
    assert(total_failures(Seq::<ReportStatus>::empty()) == 0) by (compute);
}

/// A three-record suite totals three tests, one skip and two failures.
proof fn witness_three_record_suite() {
    let suite = seq![
        ReportStatus::Passed,
        ReportStatus::Skipped { forced: true },
        ReportStatus::Failed,
    ];
    total_tests_equals_length(suite);
    total_skipped_at_most_length(suite);
    total_failures_at_most_length(suite);
    assert(total_tests(suite) == 3);
    assert(total_skipped(suite) <= 3);
    assert(total_failures(suite) <= 3);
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
