//! Row-tag matrices over the reporting collector.
//!
//! Each matrix names its generated scenario invocations and the rows the
//! collector must record. Keeping them apart from the single-scenario collector
//! assertions leaves both files inside the module line limit.

use rstest_bdd::reporting::drain as drain_reports;
use serial_test::serial;

use super::{assert_skip_record, record_with_tag, records_for};
use crate::scenarios::{
    FailOnSkippedGuard,
    row_tags_all,
    row_tags_no_placeholders,
    row_tags_no_placeholders_optional,
    row_tags_no_placeholders_required,
    row_tags_optional,
    row_tags_required,
};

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
