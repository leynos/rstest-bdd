//! Failure-context regression for Scenario Outline display names.
//!
//! The selected feature's only placeholder is in the title, and its step
//! fails. The generated panic must name the row's rendered title, not the
//! declaration template, so a developer reading the failure knows which case
//! ran.

use rstest_bdd_macros::{given, scenario};

#[given("a failing plan")]
fn failing_plan() {
    panic!("deliberate step failure for display-name context");
}

#[scenario(
    path = "tests/features/outline_display_names.feature",
    name = "Failure accepts the <plan> plan"
)]
#[should_panic(expected = "Failure accepts the pro plan")]
fn title_only_failure_reports_the_rendered_name(plan: &'static str) {
    assert_eq!(plan, "pro", "the failure fixture has one row");
}
