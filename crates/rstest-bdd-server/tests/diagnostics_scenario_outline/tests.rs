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
