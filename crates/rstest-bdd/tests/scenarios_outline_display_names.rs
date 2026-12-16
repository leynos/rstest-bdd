//! Behavioural coverage for per-row Scenario Outline display names generated
//! by `scenarios!`.
//!
//! The generated tests share a harness that passes the runtime display name
//! into the step context. The step asserts the name was rendered from the row
//! it is executing, and the harness asserts the reporting collector recorded
//! it, so a template-only or wrong-row name fails.

#[path = "common/outline_display_names.rs"]
mod support;

use rstest_bdd_macros::scenarios;

scenarios!(
    "tests/features/outline_display_names_auto",
    harness = support::RecordedNameHarness,
);

mod filtered {
    //! A dedicated autodiscovered directory under a tag filter. Only the
    //! `@fast` block of the multi-block outline survives, so the generated case
    //! renders that retained row's own title and the filtered-away `@slow` row
    //! never runs.

    use super::*;

    scenarios!(
        "tests/features/outline_display_names_filtered",
        tags = "@fast",
        harness = support::RecordedNameHarness,
    );
}
