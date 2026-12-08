//! Skip collector assertions.

use rstest_bdd::{
    assert_scenario_skipped,
    reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports},
};
use serial_test::serial;

use super::{
    FailOnSkippedGuard,
    allowed_skip,
    allowed_skip_without_message,
    assert_feature_path_suffix,
    disallowed_skip,
    row_tags_all,
    row_tags_no_placeholders,
    row_tags_no_placeholders_optional,
    row_tags_no_placeholders_required,
    row_tags_optional,
    row_tags_required,
    scenario_passes_without_skip,
};

/// Drain the collector and keep the records for one feature file.
fn records_for(feature_suffix: &str) -> Vec<ScenarioRecord> {
    drain_reports()
        .into_iter()
        .filter(|record| record.feature_path().ends_with(feature_suffix))
        .collect()
}

/// Return the single record carrying `tag`.
fn record_with_tag<'a>(records: &'a [ScenarioRecord], tag: &str) -> &'a ScenarioRecord {
    let mut matching = records
        .iter()
        .filter(|record| record.tags().iter().any(|candidate| candidate == tag));
    let Some(record) = matching.next() else {
        panic!("expected a record tagged {tag}; got {records:?}");
    };
    assert!(
        matching.next().is_none(),
        "expected exactly one record tagged {tag}; got {records:?}",
    );
    record
}

/// Assert a skip record's policy and effective tags at the reporting boundary.
fn assert_skip_record(
    record: &ScenarioRecord,
    expected_tags: &[&str],
    expected_allow_skipped: bool,
    expected_forced_failure: bool,
) {
    let actual_tags: Vec<&str> = record.tags().iter().map(String::as_str).collect();
    assert_eq!(
        actual_tags, expected_tags,
        "recorded tags must be the row's effective tag set",
    );
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "expected a skipped record for {}; got {:?}",
            record.scenario_name(),
            record.status(),
        );
    };
    assert_eq!(
        details.allow_skipped(),
        expected_allow_skipped,
        "the row's @allow_skipped decision must reach the skip record",
    );
    assert_eq!(
        details.forced_failure(),
        expected_forced_failure,
        "fail_on_skipped must combine with the row's own decision",
    );
}

#[test]
#[serial(skip_reporting)]
fn collector_records_allowed_skip_metadata() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    allowed_skip();
    drop(guard);
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single skip record");
    };
    assert_feature_path_suffix(record.feature_path(), "tests/features/skip.feature");
    assert_eq!(record.scenario_name(), "allowed skip");
    let details = assert_scenario_skipped!(
        record.status(),
        message = "skip requested for coverage",
        allow_skipped = true,
        forced_failure = false,
    );
    assert_eq!(details.message(), Some("skip requested for coverage"));
}

#[test]
#[serial(skip_reporting)]
fn collector_marks_forced_failure_skips() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    let result = std::panic::catch_unwind(disallowed_skip);
    drop(guard);
    assert!(result.is_err(), "disallowed skip should panic");
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single skip record");
    };
    let details = assert_scenario_skipped!(
        record.status(),
        message = "skip requested for coverage",
        allow_skipped = false,
        forced_failure = true,
    );
    assert_eq!(details.message(), Some("skip requested for coverage"));
}

#[test]
#[serial(skip_reporting)]
fn collector_records_passed_scenarios() {
    let _ = drain_reports();
    scenario_passes_without_skip();
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single pass record");
    };
    assert_feature_path_suffix(record.feature_path(), "tests/features/reporting.feature");
    assert_eq!(record.scenario_name(), "scenario passes");
    assert!(matches!(record.status(), ScenarioStatus::Passed));
}

#[test]
#[serial(skip_reporting)]
fn collector_records_skips_without_message() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    allowed_skip_without_message();
    drop(guard);
    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!("expected a single skip record without message");
    };
    let details = assert_scenario_skipped!(
        record.status(),
        message_absent = true,
        allow_skipped = true,
        forced_failure = false,
    );
    assert_eq!(details.message(), None);
}

/// Each Examples block's tags reach only its own rows.
///
/// The unfiltered two-block outline is invoked one row at a time so the
/// collector can pair each recorded tag set with the row that produced it.
#[test]
#[serial(skip_reporting)]
fn row_reports_carry_only_their_examples_tags() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::disable();
    row_tags_all(0, "preview");
    row_tags_all(1, "stable");
    drop(guard);

    let records = records_for("skip_allowance/row_tags.feature");
    assert_eq!(
        records.len(),
        2,
        "the two-block outline should record one skip per row: {records:?}",
    );
    assert_skip_record(
        record_with_tag(&records, "@optional"),
        &[
            "@feature_scope",
            "@scenario_scope",
            "@optional",
            "@allow_skipped",
        ],
        true,
        false,
    );
    assert_skip_record(
        record_with_tag(&records, "@required"),
        &["@feature_scope", "@scenario_scope", "@required"],
        false,
        false,
    );
}

/// With fail-on-skipped enabled, only the tagged Examples block may skip.
#[test]
#[serial(skip_reporting)]
fn only_the_tagged_examples_block_may_skip_when_failures_are_enabled() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    // The allowed row returns normally; the required row must panic.
    row_tags_all(0, "preview");
    let required = std::panic::catch_unwind(|| row_tags_all(1, "stable"));
    drop(guard);

    assert!(
        required.is_err(),
        "the row without @allow_skipped must be a forced failure",
    );
    let records = records_for("skip_allowance/row_tags.feature");
    assert_eq!(
        records.len(),
        2,
        "both rows should be recorded even when one is forced: {records:?}",
    );
    assert_skip_record(
        record_with_tag(&records, "@optional"),
        &[
            "@feature_scope",
            "@scenario_scope",
            "@optional",
            "@allow_skipped",
        ],
        true,
        false,
    );
    assert_skip_record(
        record_with_tag(&records, "@required"),
        &["@feature_scope", "@scenario_scope", "@required"],
        false,
        true,
    );
}

/// A tag filter keeps the selected row's tags and drops the sibling block's.
#[test]
#[serial(skip_reporting)]
fn filtered_examples_report_only_the_selected_rows_tags() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    row_tags_optional(0, "preview");
    let required = std::panic::catch_unwind(|| row_tags_required(0, "stable"));
    drop(guard);

    assert!(
        required.is_err(),
        "filtering to @required must not inherit @allow_skipped",
    );
    let records = records_for("skip_allowance/row_tags.feature");
    assert_eq!(
        records.len(),
        2,
        "each filtered binding should record its selected row: {records:?}",
    );
    assert_skip_record(
        record_with_tag(&records, "@optional"),
        &[
            "@feature_scope",
            "@scenario_scope",
            "@optional",
            "@allow_skipped",
        ],
        true,
        false,
    );
    assert_skip_record(
        record_with_tag(&records, "@required"),
        &["@feature_scope", "@scenario_scope", "@required"],
        false,
        true,
    );
}

/// An outline whose steps contain no placeholders still selects per-row policy.
#[test]
#[serial(skip_reporting)]
fn rows_without_placeholders_report_their_own_tags() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::disable();
    row_tags_no_placeholders(0, "preview");
    row_tags_no_placeholders(1, "stable");
    drop(guard);

    let records = records_for("skip_allowance/row_tags_no_placeholders.feature");
    assert_eq!(
        records.len(),
        2,
        "both rows of the placeholder-free outline should be recorded: {records:?}",
    );
    assert_skip_record(
        record_with_tag(&records, "@optional"),
        &[
            "@feature_scope",
            "@scenario_scope",
            "@optional",
            "@allow_skipped",
        ],
        true,
        false,
    );
    assert_skip_record(
        record_with_tag(&records, "@required"),
        &["@feature_scope", "@scenario_scope", "@required"],
        false,
        false,
    );
}

/// Filtering a placeholder-free outline still selects the row's own policy.
#[test]
#[serial(skip_reporting)]
fn filtered_placeholder_free_rows_keep_their_own_policy() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::enable();
    row_tags_no_placeholders_optional(0, "preview");
    let required = std::panic::catch_unwind(|| row_tags_no_placeholders_required(0, "stable"));
    drop(guard);

    assert!(
        required.is_err(),
        "the required row must stay a forced failure after filtering",
    );
    let records = records_for("skip_allowance/row_tags_no_placeholders.feature");
    assert_eq!(
        records.len(),
        2,
        "each filtered binding should record its selected row: {records:?}",
    );
    assert_skip_record(
        record_with_tag(&records, "@optional"),
        &[
            "@feature_scope",
            "@scenario_scope",
            "@optional",
            "@allow_skipped",
        ],
        true,
        false,
    );
    assert_skip_record(
        record_with_tag(&records, "@required"),
        &["@feature_scope", "@scenario_scope", "@required"],
        false,
        true,
    );
}
