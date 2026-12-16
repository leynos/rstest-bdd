//! Behavioural tests for per-row Scenario Outline display names through
//! `#[scenario]`.
//!
//! Every test binds a harness that passes the runtime display name into the
//! step context. The step asserts that the name was rendered from the row it
//! is executing, and the harness asserts the reporting collector recorded the
//! same name. A template-only implementation fails both assertions.

#[path = "common/outline_display_names.rs"]
mod support;

use rstest_bdd_macros::scenario;

/// A title whose only placeholder is in the scenario name still renders.
#[scenario(
    path = "tests/features/outline_display_names.feature",
    name = "Title-only accepts the <plan> plan",
    harness = support::RecordedNameHarness,
)]
fn title_only_outline_uses_rendered_name(plan: &'static str) {
    assert!(
        matches!(plan, "basic" | "pro"),
        "the title-only fixture has two rows, each rendering its own title; got {plan:?}",
    );
}

/// Each row's metadata name is rendered from that row's values.
#[scenario(
    path = "tests/features/outline_display_names.feature",
    name = "Correlated accepts the <plan> plan",
    harness = support::RecordedNameHarness,
)]
fn each_outline_row_uses_its_own_rendered_name(plan: &'static str) {
    assert!(
        matches!(plan, "basic" | "pro"),
        "unexpected example row: {plan}"
    );
}

/// `name = ...` continues to select the outline declaration template.
#[scenario(
    path = "tests/features/outline_display_names.feature",
    name = "Selected accepts the <plan> plan",
    harness = support::RecordedNameHarness,
)]
fn declaration_name_selects_the_outline_template(plan: &'static str) {
    assert!(
        matches!(plan, "basic" | "pro"),
        "unexpected example row: {plan}"
    );
}

/// Filtering away an earlier Examples block cannot shift a later row's title.
#[scenario(
    path = "tests/features/outline_display_names.feature",
    name = "Filtered accepts the <plan> plan",
    tags = "@fast",
    harness = support::RecordedNameHarness,
)]
fn tag_filter_keeps_the_retained_rows_title(plan: &'static str) {
    assert_eq!(plan, "pro", "only the @fast block survives the filter");
}

/// A row is excluded only when every cell is empty, so a row with one blank
/// cell still executes and renders the blank as empty text in its title.
#[scenario(
    path = "tests/features/outline_display_names.feature",
    name = "Partial <plan> plan (<note>)",
    harness = support::RecordedNameHarness,
)]
fn a_partly_blank_row_executes_with_its_rendered_title(plan: &'static str, note: &'static str) {
    assert_eq!(plan, "basic", "the partly blank fixture has one row");
    assert_eq!(
        note, "",
        "the blank cell must be passed through as empty text",
    );
}
