//! Behavioural tests for table/docstring expectation mismatch diagnostics.
//!
//! These tests verify that diagnostics are correctly emitted when a step
//! definition's data table or docstring expectations don't match what's
//! provided in the feature file.

mod support;

use rstest::{fixture, rstest};
use rstest_bdd_server::{
    handlers::compute_table_docstring_mismatch_diagnostics,
    server::ServerState,
};
use support::{ScenarioBuilder, TestScenario};
use tempfile::TempDir;

/// Fixture providing a fresh scenario builder for each test.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn scenario_builder() -> ScenarioBuilder { ScenarioBuilder::new() }

// ─────────────────────────────────────────────────────────────────────────────
// Test-local helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Helper to compute table/docstring mismatch diagnostics for a feature file.
///
/// # Examples
///
/// ```ignore
/// use rstest_bdd_server::server::ServerState;
/// use tempfile::TempDir;
///
/// let state: ServerState = unimplemented!("obtain from ScenarioBuilder");
/// let dir: TempDir = unimplemented!("obtain from ScenarioBuilder");
///
/// let diagnostics = compute_table_docstring_diagnostics(&state, &dir, "test.feature");
/// assert!(diagnostics.is_empty());
/// ```
#[expect(clippy::expect_used, reason = "test helper uses expect for clarity")]
fn compute_table_docstring_diagnostics(
    state: &ServerState,
    dir: &TempDir,
    filename: impl AsRef<str>,
) -> Vec<rstest_bdd_server::lsp::Diagnostic> {
    let path = dir.path().join(filename.as_ref());
    let feature_index = state.feature_index(&path).expect("feature index");
    compute_table_docstring_mismatch_diagnostics(state, feature_index)
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[rstest]
#[case::table_not_expected(
    // Feature has table, Rust doesn't expect it
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      | col |\n",
        "      | val |\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"a step\")]\n",
        "fn a_step() {}\n",
    ),
    1,
    Some("does not expect"),
)]
#[case::table_expected(
    // Rust expects table, feature doesn't have one
    concat!("Feature: test\n", "  Scenario: s\n", "    Given a step\n"),
    concat!(
        "use rstest_bdd_macros::given;\n",
        "use rstest_bdd::DataTable;\n\n",
        "#[given(\"a step\")]\n",
        "fn a_step(datatable: DataTable) {}\n",
    ),
    1,
    Some("expects a data table"),
)]
#[case::docstring_not_expected(
    // Feature has docstring, Rust doesn't expect it
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      content\n",
        "      \"\"\"\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"a step\")]\n",
        "fn a_step() {}\n",
    ),
    1,
    Some("does not expect"),
)]
#[case::docstring_expected(
    // Rust expects docstring, feature doesn't have one
    concat!("Feature: test\n", "  Scenario: s\n", "    Given a step\n"),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"a step\")]\n",
        "fn a_step(docstring: String) {}\n",
    ),
    1,
    Some("expects a doc string"),
)]
#[case::matched_table(
    // Both feature and Rust have table - no diagnostic
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      | col |\n",
        "      | val |\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n",
        "use rstest_bdd::DataTable;\n\n",
        "#[given(\"a step\")]\n",
        "fn a_step(datatable: DataTable) {}\n",
    ),
    0,
    None,
)]
#[case::matched_docstring(
    // Both feature and Rust have docstring - no diagnostic
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      some content\n",
        "      \"\"\"\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"a step\")]\n",
        "fn a_step(docstring: String) {}\n",
    ),
    0,
    None,
)]
fn table_docstring_validation(
    scenario_builder: ScenarioBuilder,
    #[case] feature_content: &str,
    #[case] rust_content: &str,
    #[case] expected_count: usize,
    #[case] message_substring: Option<&str>,
) {
    let TestScenario { dir, state } = scenario_builder
        .with_feature("test.feature", feature_content)
        .with_rust_steps("steps.rs", rust_content)
        .build();

    let diagnostics = compute_table_docstring_diagnostics(&state, &dir, "test.feature");

    assert_eq!(
        diagnostics.len(),
        expected_count,
        "expected {expected_count} diagnostic(s)"
    );
    if let Some(substring) = message_substring {
        let diag = diagnostics.first().expect("checked count > 0");
        assert!(
            diag.message.contains(substring),
            "diagnostic message should contain '{substring}'"
        );
    }
}

#[rstest]
fn table_diagnostic_ranges_use_utf16_columns(scenario_builder: ScenarioBuilder) {
    let feature = concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given hello 😀 step\n",
        "      | col |\n",
        "      | val |\n",
    );
    let rust = concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"hello 😀 step\")]\n",
        "fn hello_step() {}\n",
    );
    let TestScenario { dir, state } = scenario_builder
        .with_feature("test.feature", feature)
        .with_rust_steps("steps.rs", rust)
        .build();

    let diagnostics = compute_table_docstring_diagnostics(&state, &dir, "test.feature");
    let ranges: Vec<_> = diagnostics
        .iter()
        .map(|diag| {
            (
                diag.range.start.line,
                diag.range.start.character,
                diag.range.end.line,
                diag.range.end.character,
            )
        })
        .collect();
    assert_eq!(
        ranges,
        [(3, 6, 5, 0)],
        concat!(
            "the table diagnostic should span the table block, whose gherkin ",
            "span includes the final row's newline"
        )
    );

    let step_range = step_range(&state, &dir);
    assert_eq!(
        step_range,
        (2, 4, 2, 23),
        "the step range should count the emoji as two UTF-16 code units"
    );
}

#[rstest]
fn docstring_diagnostic_ranges_use_utf16_columns(scenario_builder: ScenarioBuilder) {
    let feature = concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given hello 😀 step\n",
        "      \"\"\"\n",
        "      content\n",
        "      \"\"\"\n",
    );
    let rust = concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"hello 😀 step\")]\n",
        "fn hello_step() {}\n",
    );
    let TestScenario { dir, state } = scenario_builder
        .with_feature("test.feature", feature)
        .with_rust_steps("steps.rs", rust)
        .build();

    let diagnostics = compute_table_docstring_diagnostics(&state, &dir, "test.feature");
    let ranges: Vec<_> = diagnostics
        .iter()
        .map(|diag| {
            (
                diag.range.start.line,
                diag.range.start.character,
                diag.range.end.line,
                diag.range.end.character,
            )
        })
        .collect();
    assert_eq!(
        ranges,
        [(3, 0, 5, 9)],
        "the docstring diagnostic should span the delimited block"
    );
}

/// Return the cached span range of the single step in a feature file.
fn step_range(state: &ServerState, dir: &TempDir) -> (u32, u32, u32, u32) {
    use rstest_bdd_server::handlers::util::span_to_lsp_range;

    let path = dir.path().join("test.feature");
    let Some(feature_index) = state.feature_index(&path) else {
        panic!("feature index should exist for {}", path.display());
    };
    let Some(step) = feature_index.steps.first() else {
        panic!("the feature should contain one step");
    };
    let range = span_to_lsp_range(feature_index.line_index(), step.span);
    (
        range.start.line,
        range.start.character,
        range.end.line,
        range.end.character,
    )
}
