//! Behavioural tests for per-row Examples tags through `scenarios!`.
//!
//! Each generated test is delegated to [`RowTagHarness`], which inspects the
//! metadata handed to a harness adapter before running the scenario. The
//! harness sees the same per-row tag set that in-process reporting records:
//! feature and scenario tags plus the tags of the one Examples block that
//! produced the row, and no tags from sibling blocks.

use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use rstest_bdd_macros::{given, scenarios};

#[given("the {provider} integration is unavailable")]
fn unavailable_integration(provider: String) {
    let message = format!("{provider} integration is unavailable");
    drop(provider);
    rstest_bdd::skip!(message);
}

#[given("a scenario will be skipped")]
fn skip_scenario() {
    rstest_bdd::skip!("skip requested for coverage");
}

/// Assert per-row tag composition on the harness metadata boundary.
#[derive(Default)]
struct RowTagHarness;

impl HarnessAdapter for RowTagHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        let metadata = request.metadata();
        let tags = metadata.tags();
        let has_optional = tags.iter().any(|tag| tag == "@optional");
        let has_required = tags.iter().any(|tag| tag == "@required");
        assert!(
            has_optional ^ has_required,
            "each case must carry exactly one Examples block's tags, got {tags:?}",
        );
        assert_eq!(
            tags.iter().any(|tag| tag == "@allow_skipped"),
            has_optional,
            "@allow_skipped must belong only to the optional block, got {tags:?}",
        );
        assert!(
            tags.iter().any(|tag| tag == "@feature_scope"),
            "feature tags must reach every row, got {tags:?}",
        );
        assert!(
            tags.iter().any(|tag| tag == "@scenario_scope"),
            "scenario tags must reach every row, got {tags:?}",
        );

        Ok(request.run_without_context())
    }
}

mod all_rows {
    //! Unfiltered discovery generates both blocks' rows.

    use super::*;

    scenarios!("tests/features/row_tags", harness = RowTagHarness);
}

mod optional_rows {
    //! A tag filter keeps only the block that names it.

    use super::*;

    scenarios!(
        "tests/features/row_tags",
        tags = "@optional",
        harness = RowTagHarness,
    );
}

mod required_rows {
    //! The sibling block must not inherit `@allow_skipped`.

    use super::*;

    scenarios!(
        "tests/features/row_tags",
        tags = "@required",
        harness = RowTagHarness,
    );
}
