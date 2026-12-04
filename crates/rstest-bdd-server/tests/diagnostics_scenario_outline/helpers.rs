//! Shared scenario-outline diagnostic setup.

use super::*;

/// Fixture providing a fresh scenario builder for each test.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
pub(crate) fn scenario_builder() -> ScenarioBuilder { ScenarioBuilder::new() }

// ─────────────────────────────────────────────────────────────────────────────
// Test-local helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Helper to compute scenario outline column diagnostics for a feature file.
#[expect(clippy::expect_used, reason = "test helper uses expect for clarity")]
pub(crate) fn compute_outline_column_diagnostics(
    state: &ServerState,
    dir: &TempDir,
    filename: impl AsRef<str>,
) -> Vec<rstest_bdd_server::lsp::Diagnostic> {
    let path = dir.path().join(filename.as_ref());
    let feature_index = state.feature_index(&path).expect("feature index");
    compute_scenario_outline_column_diagnostics(feature_index)
}

/// Helper to build a test scenario and compute diagnostics.
pub(crate) fn setup_and_compute_diagnostics(
    scenario_builder: ScenarioBuilder,
    feature_content: &str,
) -> Vec<rstest_bdd_server::lsp::Diagnostic> {
    let TestScenario { dir, state } = scenario_builder
        .with_feature("test.feature", feature_content)
        .with_rust_steps("steps.rs", "// no step definitions\n")
        .build();
    compute_outline_column_diagnostics(&state, &dir, "test.feature")
}
