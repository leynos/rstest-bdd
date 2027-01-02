//! Behavioural tests for placeholder count mismatch diagnostics.
//!
//! These tests verify that diagnostics are correctly emitted when a step
//! pattern's placeholder count doesn't match the function's step argument count.

mod support;

use rstest::{fixture, rstest};
use rstest_bdd_server::{handlers::compute_signature_mismatch_diagnostics, server::ServerState};
use support::{ScenarioBuilder, TestScenario};
use tempfile::TempDir;

/// Fixture providing a fresh scenario builder for each test.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn scenario_builder() -> ScenarioBuilder { ScenarioBuilder::new() }

// ─────────────────────────────────────────────────────────────────────────────
// Test-local helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Helper to compute placeholder mismatch diagnostics for a Rust file.
fn compute_placeholder_diagnostics(
    state: &ServerState,
    dir: &TempDir,
    filename: impl AsRef<str>,
) -> Vec<rstest_bdd_server::lsp::Diagnostic> {
    let path = dir.path().join(filename.as_ref());
    compute_signature_mismatch_diagnostics(state, &path)
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[rstest]
#[case::missing_parameter(
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count} apples\")]\n",
        "fn have_apples() {}\n",
    ),
    1,
    Some("1 placeholder"),
)]
#[case::extra_placeholder(
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 red apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count} {color} apples\")]\n",
        "fn have_apples(count: u32) {}\n",
    ),
    1,
    Some("2 placeholder"),
)]
#[case::malformed_pattern_excluded(
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count:} apples\")]\n",
        "fn have_apples(count: u32) {}\n",
    ),
    0,
    None,
)]
#[case::correct_signature(
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count} apples\")]\n",
        "fn have_apples(count: u32) {}\n",
    ),
    0,
    None,
)]
#[case::repeated_placeholder_name_stays_quiet(
    // One parameter binds a repeated placeholder name once; the macro accepts
    // a single `x: u32` for `{x} and {x}`, so the server must not warn.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I compare 5 with 10\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I compare {x} with {x}\")]\n",
        "fn compare(x: u32) {}\n",
    ),
    0,
    None,
)]
#[case::bundle_supplies_every_placeholder(
    // A `#[step_args]` bundle supplies every placeholder at once, so a single
    // parameter for two placeholders is not an arity mismatch.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 red apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count} {colour} apples\")]\n",
        "fn have_apples(#[step_args] args: AppleArgs) {}\n",
    ),
    0,
    None,
)]
#[case::explicit_from_binds_placeholder(
    // An explicit `#[from]` binds the named placeholder even though the
    // parameter is not named after it.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count} apples\")]\n",
        "fn have_apples(#[from(count)] amount: u32) {}\n",
    ),
    0,
    None,
)]
#[case::reserved_placeholder_name_preempts_datatable(
    // The parameter is literally named `datatable`, which matches the
    // placeholder, so the macro treats it as a step argument rather than a
    // data table and the signature is satisfied.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given rows {datatable}\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"rows {datatable}\")]\n",
        "fn rows(datatable: Vec<Vec<String>>) {}\n",
    ),
    0,
    None,
)]
#[case::reserved_from_swaps_the_claimed_placeholders(
    // The reserved identifiers appear on both parameters, but each explicit
    // `#[from]` override supplies the other parameter's placeholder. Both
    // placeholders are claimed, so the server must stay quiet.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given rows {docstring} {x}\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"rows {docstring} {x}\")]\n",
        "fn rows(#[from(x)] docstring: String, #[from(docstring)] other: String) {}\n",
    ),
    0,
    None,
)]
#[case::underscore_placeholder_prefix_does_not_consume(
    // `{_datatable}` is not literally `datatable`; the parameter stays a data
    // table, so the placeholder is unclaimed and the mismatch is proven.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given rows x\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"rows {_datatable}\")]\n",
        "fn rows(datatable: Vec<Vec<String>>) {}\n",
    ),
    1,
    Some("1 placeholder"),
)]
#[case::underscore_prefixed_parameter_binds_placeholder(
    // `_count` normalizes to `count`, which binds the `{count}` placeholder.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count} apples\")]\n",
        "fn have_apples(_count: u32) {}\n",
    ),
    0,
    None,
)]
#[case::unprovable_signature_stays_quiet(
    // A non-identifier pattern makes the macro's classification uninferable
    // from the index, so the server must suppress the warning rather than
    // risk a false arity mismatch.
    concat!(
        "Feature: test\n",
        "  Scenario: s\n",
        "    Given I have 5 apples\n",
    ),
    concat!(
        "use rstest_bdd_macros::given;\n\n",
        "#[given(\"I have {count} apples\")]\n",
        "fn have_apples((a, b): (u32, u32)) {}\n",
    ),
    0,
    None,
)]
fn placeholder_count_validation(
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

    let diagnostics = compute_placeholder_diagnostics(&state, &dir, "steps.rs");

    assert_eq!(
        diagnostics.len(),
        expected_count,
        "expected {expected_count} diagnostic(s)"
    );
    if let Some(substring) = message_substring {
        let Some(diag) = diagnostics.first() else {
            panic!("expected at least one diagnostic to check message substring");
        };
        assert!(
            diag.message.contains(substring),
            "diagnostic message should contain '{substring}'"
        );
    }
}
