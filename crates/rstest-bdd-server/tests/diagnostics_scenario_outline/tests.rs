//! Scenario outline column-validation cases and helpers.

#[path = "../support/mod.rs"]
mod support;

use rstest::{fixture, rstest};
use rstest_bdd_server::{
    handlers::compute_scenario_outline_column_diagnostics,
    server::ServerState,
};
use support::{ScenarioBuilder, TestScenario};
use tempfile::TempDir;

#[path = "helpers.rs"]
mod helpers;
#[path = "matrix.rs"]
mod matrix;
#[path = "scoping.rs"]
mod scoping;

pub(crate) use helpers::*;

#[rstest]
fn outline_diagnostic_ranges_use_utf16_columns(scenario_builder: ScenarioBuilder) {
    let feature = concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given hello 😀 <missing>\n",
        "    Examples:\n",
        "      | present |\n",
        "      | value   |\n",
    );
    let diagnostics = setup_and_compute_diagnostics(scenario_builder, feature);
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
        [(2, 4, 2, 28), (4, 8, 4, 15)],
        "outline diagnostics should use the cached UTF-16 ranges"
    );
}
