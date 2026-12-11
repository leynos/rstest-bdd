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

/// Effective tags shared by every optional-provider row.
const OPTIONAL_ROW_TAGS: &[&str] = &[
    "@feature_scope",
    "@scenario_scope",
    "@optional",
    "@allow_skipped",
];

/// Effective tags shared by every required-provider row.
const REQUIRED_ROW_TAGS: &[&str] = &["@feature_scope", "@scenario_scope", "@required"];

/// One generated scenario invocation in a row-tag matrix.
struct RowInvocation {
    /// Generated scenario function to call.
    run: fn(usize, &'static str),
    /// Hidden case index to pass.
    index: usize,
    /// Examples row value to pass.
    provider: &'static str,
    /// Whether fail-on-skipped must make this invocation panic.
    should_panic: bool,
}

impl RowInvocation {
    /// Construct one row invocation for a matrix.
    const fn new(
        run: fn(usize, &'static str),
        index: usize,
        provider: &'static str,
        should_panic: bool,
    ) -> Self {
        Self {
            run,
            index,
            provider,
            should_panic,
        }
    }
}

/// One recorded row a matrix expects to find.
struct ExpectedRow {
    /// Tag that identifies the row in the collector output.
    tag: &'static str,
    /// Complete effective tag set for the row.
    tags: &'static [&'static str],
    /// Effective skip permission recorded for the row.
    allow_skipped: bool,
    /// Whether fail-on-skipped forced a failure.
    forced_failure: bool,
}

impl ExpectedRow {
    /// Construct one expected row for a matrix.
    const fn new(
        tag: &'static str,
        tags: &'static [&'static str],
        allow_skipped: bool,
        forced_failure: bool,
    ) -> Self {
        Self {
            tag,
            tags,
            allow_skipped,
            forced_failure,
        }
    }
}

/// One complete row-tag matrix scenario.
struct MatrixCase {
    /// Human-readable case name used in assertion diagnostics.
    name: &'static str,
    /// Feature file suffix used to select collected records.
    feature_suffix: &'static str,
    /// Whether fail-on-skipped is enabled for this matrix.
    fail_on_skipped: bool,
    /// Scenario invocations to run.
    invocations: &'static [RowInvocation],
    /// Rows the collector must record.
    expected: &'static [ExpectedRow],
}

/// Run one row-tag matrix under its controlled fail-on-skipped policy.
///
/// Each invocation is called once with its own hidden case index, then the
/// collected records are matched by tag against the expected row set. This
/// keeps the assertion shape identical across filtered, unfiltered, and
/// placeholder-free outlines.
fn assert_row_tag_matrix(case: &MatrixCase) {
    let _ = drain_reports();
    let guard = if case.fail_on_skipped {
        FailOnSkippedGuard::enable()
    } else {
        FailOnSkippedGuard::disable()
    };
    for invocation in case.invocations {
        let run = invocation.run;
        let index = invocation.index;
        let provider = invocation.provider;
        let result = std::panic::catch_unwind(|| run(index, provider));
        assert_eq!(
            result.is_err(),
            invocation.should_panic,
            "case {:?}: the invocation for {provider:?} had the wrong panic outcome",
            case.name,
        );
    }
    drop(guard);

    let records = records_for(case.feature_suffix);
    assert_eq!(
        records.len(),
        case.expected.len(),
        "case {:?} should record one skip per expected row: {records:?}",
        case.name,
    );
    for row in case.expected {
        assert_skip_record(
            record_with_tag(&records, row.tag),
            row.tags,
            row.allow_skipped,
            row.forced_failure,
        );
    }
}

/// Row-tag matrices: unfiltered, filtered, and placeholder-free outlines.
const MATRIX_CASES: &[MatrixCase] = &[
    MatrixCase {
        name: "unfiltered two-block outline",
        feature_suffix: "skip_allowance/row_tags.feature",
        fail_on_skipped: false,
        invocations: &[
            RowInvocation::new(row_tags_all, 0, "preview", false),
            RowInvocation::new(row_tags_all, 1, "stable", false),
        ],
        expected: &[
            ExpectedRow::new("@optional", OPTIONAL_ROW_TAGS, true, false),
            ExpectedRow::new("@required", REQUIRED_ROW_TAGS, false, false),
        ],
    },
    MatrixCase {
        name: "unfiltered outline with failures enabled",
        feature_suffix: "skip_allowance/row_tags.feature",
        fail_on_skipped: true,
        invocations: &[
            RowInvocation::new(row_tags_all, 0, "preview", false),
            RowInvocation::new(row_tags_all, 1, "stable", true),
        ],
        expected: &[
            ExpectedRow::new("@optional", OPTIONAL_ROW_TAGS, true, false),
            ExpectedRow::new("@required", REQUIRED_ROW_TAGS, false, true),
        ],
    },
    MatrixCase {
        name: "tag-filtered selections",
        feature_suffix: "skip_allowance/row_tags.feature",
        fail_on_skipped: true,
        invocations: &[
            RowInvocation::new(row_tags_optional, 0, "preview", false),
            RowInvocation::new(row_tags_required, 0, "stable", true),
        ],
        expected: &[
            ExpectedRow::new("@optional", OPTIONAL_ROW_TAGS, true, false),
            ExpectedRow::new("@required", REQUIRED_ROW_TAGS, false, true),
        ],
    },
    MatrixCase {
        name: "placeholder-free outline",
        feature_suffix: "skip_allowance/row_tags_no_placeholders.feature",
        fail_on_skipped: false,
        invocations: &[
            RowInvocation::new(row_tags_no_placeholders, 0, "preview", false),
            RowInvocation::new(row_tags_no_placeholders, 1, "stable", false),
        ],
        expected: &[
            ExpectedRow::new("@optional", OPTIONAL_ROW_TAGS, true, false),
            ExpectedRow::new("@required", REQUIRED_ROW_TAGS, false, false),
        ],
    },
    MatrixCase {
        name: "placeholder-free filtered selections",
        feature_suffix: "skip_allowance/row_tags_no_placeholders.feature",
        fail_on_skipped: true,
        invocations: &[
            RowInvocation::new(row_tags_no_placeholders_optional, 0, "preview", false),
            RowInvocation::new(row_tags_no_placeholders_required, 0, "stable", true),
        ],
        expected: &[
            ExpectedRow::new("@optional", OPTIONAL_ROW_TAGS, true, false),
            ExpectedRow::new("@required", REQUIRED_ROW_TAGS, false, true),
        ],
    },
];

/// Each Examples block's tags reach only its own rows and decide skip policy.
#[test]
#[serial(skip_reporting)]
fn row_tag_matrices_keep_tags_and_skip_policy() {
    for case in MATRIX_CASES {
        assert_row_tag_matrix(case);
    }
}
