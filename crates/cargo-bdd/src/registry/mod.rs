//! Registry collection helpers shared by the CLI subcommands.
//!
//! Collection runs three kinds of child process through the harness supervisor
//! in [`collector`]: `cargo metadata`, each test target's `cargo test --no-run`
//! build, and each built test binary with `--dump-steps`. This module keeps the
//! registry data types, the per-binary capture classification helpers, and the
//! public entry point; the process adaptation lives in [`collector`], the
//! bounded decoders in [`decode`], the dump preflight in [`dump`], and the
//! cumulative byte and entry accounting in [`admission`].

use std::{
    path::PathBuf,
    time::Duration,
};

use cargo_metadata::{Message, TargetKind};
use serde::Deserialize;

mod admission;
mod collector;
mod decode;
mod dump;
mod limits;

pub(crate) use collector::collect_registry;

/// The wall-clock bound for each supervised child invocation.
///
/// Matches the harness's 5-minute default invocation deadline so metadata,
/// builds, and dumps share one bound. Kept here as a named constant because
/// the harness does not re-export its default bound.
pub(crate) const INVOCATION_TIMEOUT: Duration = Duration::from_secs(300);

/// Registry step entry including location metadata and execution status.
#[derive(Debug, Deserialize, Clone)]
pub(crate) struct Step {
    #[serde(default = "default_global_library")]
    /// Stable library identity that owns the step.
    pub library: String,
    /// Gherkin keyword for the step.
    pub keyword: String,
    /// Registered step pattern.
    pub pattern: String,
    /// Source file containing the step definition.
    pub file: String,
    /// Source line containing the step definition.
    pub line: u32,
    /// Whether the step was executed by a scenario.
    pub used: bool,
}

/// Step definition that was bypassed when a scenario requested a skip.
#[derive(Debug, Deserialize, Clone)]
pub(crate) struct BypassedStep {
    #[serde(default = "default_global_library")]
    /// Stable library identity that owns the bypassed step.
    pub library: String,
    /// Gherkin keyword for the step.
    pub keyword: String,
    /// Registered step pattern.
    pub pattern: String,
    /// Source file containing the step definition.
    pub file: String,
    /// Source line containing the step definition.
    pub line: u32,
    /// Feature containing the skipped scenario.
    pub feature_path: String,
    /// Name of the skipped scenario.
    pub scenario_name: String,
    #[serde(default)]
    /// Source line of the skipped scenario.
    pub scenario_line: u32,
    #[serde(default)]
    /// Tags attached to the skipped scenario.
    pub tags: Vec<String>,
    #[serde(default = "default_global_libraries")]
    /// Closed library identities selected by the skipped scenario.
    pub libraries: Vec<String>,
    /// Optional reason recorded for the skip.
    pub reason: Option<String>,
}

/// Scenario outcome labels.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ScenarioOutcome {
    /// The scenario completed successfully.
    Passed,
    /// The scenario was skipped.
    Skipped,
}

/// Registry scenario entry including metadata and skip flags.
#[derive(Debug, Deserialize, Clone)]
pub(crate) struct Scenario {
    /// Feature containing the scenario.
    pub feature_path: String,
    #[serde(rename = "scenario_name")]
    /// Scenario name.
    pub name: String,
    /// Scenario execution outcome.
    pub status: ScenarioOutcome,
    /// Optional execution message.
    pub message: Option<String>,
    /// Whether the scenario may be skipped.
    pub allow_skipped: bool,
    /// Whether the scenario was forced to fail.
    pub forced_failure: bool,
    #[serde(default)]
    /// Source line of the scenario.
    pub line: u32,
    #[serde(default)]
    /// Tags attached to the scenario.
    pub tags: Vec<String>,
    #[serde(default = "default_global_libraries")]
    /// Closed library identities selected by the scenario.
    pub libraries: Vec<String>,
}

/// Aggregated registry export holding every collected step and scenario from a
/// test run; serde defaults ensure absent collections deserialize as empty
/// vectors to simplify merges.
#[derive(Debug, Deserialize, Clone, Default)]
#[serde(default)]
pub(crate) struct RegistryDump {
    /// Registered step definitions.
    pub steps: Vec<Step>,
    /// Collected scenario outcomes.
    pub scenarios: Vec<Scenario>,
    /// Steps bypassed by skipped scenarios.
    pub bypassed_steps: Vec<BypassedStep>,
}

impl RegistryDump {
    /// Append the entries from another registry dump, preserving order.
    ///
    /// Admission to the cumulative budgets happens in [`collector`] before
    /// this runs, so a refused dump never reaches here.
    pub(crate) fn merge(&mut self, mut other: Self) {
        self.steps.append(&mut other.steps);
        self.scenarios.append(&mut other.scenarios);
        self.bypassed_steps.append(&mut other.bypassed_steps);
    }
}

/// Deserialize a registry dump while ignoring unknown fields.
///
/// Used by the typed decode after the complete document has been preflighted;
/// unknown fields stay lenient so newer producers can extend the schema.
fn parse_registry_dump(bytes: &[u8]) -> serde_json::Result<RegistryDump> {
    // Deliberately lenient: unknown fields are ignored so newer rstest-bdd
    // versions can extend the registry dump schema without breaking older
    // cargo-bdd consumers.
    serde_json::from_slice(bytes)
}

/// Determine whether stderr output indicates the test binary does not
/// recognize the `--dump-steps` flag.
pub(crate) fn is_unrecognized_dump_steps(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.lines().any(|line| {
        let mentions_flag = line.contains("--dump-steps") || line.contains("'dump-steps'");
        mentions_flag
            && [
                "unrecognized option",
                "wasn't expected",
                "unknown option",
                "invalid option",
                "unexpected argument",
            ]
            .iter()
            .any(|pattern| line.contains(pattern))
    })
}

/// Attempt to extract the test executable path from a Cargo message.
pub(crate) fn extract_test_executable(msg: &Message) -> Option<PathBuf> {
    match msg {
        Message::CompilerArtifact(artefact)
            if artefact
                .target
                .kind
                .iter()
                .any(|kind| kind == &TargetKind::Test) =>
        {
            artefact.executable.clone().map(PathBuf::from)
        }
        _ => None,
    }
}

#[cfg(test)]
mod admission_tests;
#[cfg(test)]
mod decode_tests;
#[cfg(test)]
mod tests;

/// Stable identity assigned to steps from legacy unscoped suites.
const GLOBAL_LIBRARY: &str = "rstest_bdd::global";

/// Supply the global identity when reading an older step dump.
fn default_global_library() -> String { GLOBAL_LIBRARY.to_owned() }

/// Supply the global scope when reading older scenario and bypass dumps.
fn default_global_libraries() -> Vec<String> { vec![default_global_library()] }
