//! Behavioural tests for per-row Examples tags through `scenarios!`.
//!
//! Each generated test is delegated to [`RowTagHarness`], which inspects the
//! metadata handed to a harness adapter, runs the scenario, and compares the
//! recorded report with that metadata. The harness sees the same per-row tag
//! set that in-process reporting records: feature and scenario tags plus the
//! tags of the one Examples block that produced the row, and no tags from
//! sibling blocks.
//!
//! A child-process matrix runs the generated `rstest` cases directly, with
//! fail-on-skipped enabled and disabled, so the tests also prove that the
//! generated cases bind the right row rather than only that the token helpers
//! agree with each other.

use harness::RowTagHarness;
use rstest_bdd_macros::scenarios;

#[path = "common/row_tag_child_matrix.rs"]
mod row_tag_child_matrix;

#[path = "row_tags/child_matrix.rs"]
mod child_matrix;

#[path = "row_tags/harness.rs"]
mod harness;

mod all_rows {
    //! Unfiltered discovery generates every block's rows.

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
