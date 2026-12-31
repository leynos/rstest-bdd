//! The live queries that produce a cache miss's answer.
//!
//! Both queries run in the fixture build's own environment, because a
//! `CARGO_HOME`, registry setting, target selection or offline flag the build
//! is given changes the graph the build resolves. They are bounded by the
//! caller's shared budget, so a contended package cache reports its own
//! timeout instead of outlasting the assertion that asked.

use std::{path::Path, time::Duration};

use eyre::{Context, Result};
use rstest_bdd_harness::nested_cargo;

use super::{
    super::{
        budget::Budget,
        closure::{COLD_CACHE_REMEDY, fixture_dependency_closure},
        fixture_dir,
    },
    FixtureGraph,
    record,
};

/// The two graph queries a live resolution runs.
///
/// Production runs them through Cargo. A regression supplies a recording or
/// refusing implementation so it exercises the real resolution composition
/// without spawning a package-resolving process.
pub(in crate::preparation) trait GraphQueries {
    /// The fixture's dependency closure, as `cargo tree` prints it.
    ///
    /// # Errors
    ///
    /// Returns the query's resolution or subprocess error.
    fn closure(
        &mut self,
        environment: &nested_cargo::NestedCargoEnv,
        timeout: Duration,
    ) -> Result<Vec<String>>;

    /// The fixture's raw `cargo metadata` JSON object.
    ///
    /// # Errors
    ///
    /// Returns the query's resolution or subprocess error.
    fn metadata(
        &mut self,
        environment: &nested_cargo::NestedCargoEnv,
        timeout: Duration,
    ) -> Result<String>;
}

/// The production queries, run by the Cargo the fixture build uses.
pub(in crate::preparation) struct CargoQueries;

impl GraphQueries for CargoQueries {
    fn closure(
        &mut self,
        environment: &nested_cargo::NestedCargoEnv,
        timeout: Duration,
    ) -> Result<Vec<String>> {
        fixture_dependency_closure(environment, timeout)
    }

    fn metadata(
        &mut self,
        environment: &nested_cargo::NestedCargoEnv,
        timeout: Duration,
    ) -> Result<String> {
        metadata(environment, timeout)
    }
}

/// Resolve both halves of the graph with live, bounded Cargo commands.
///
/// `budget` is shared by the two commands: the second is capped by what the
/// first left, so their sum cannot outlast the caller's deadline. The
/// preparation test passes its own generous budget; the lazy `cargo test` path
/// passes the timed gate's.
///
/// # Errors
///
/// Returns the deadline's refusal when no budget is left for a command, and
/// either query's resolution or subprocess error.
pub(super) fn resolve_live(
    environment: &nested_cargo::NestedCargoEnv,
    budget: Budget,
) -> Result<FixtureGraph> {
    resolve_live_with(environment, budget, &mut CargoQueries)
}

/// [`resolve_live`] with the two queries supplied by the caller.
///
/// The resolution composition — deadline capping, query order, metadata
/// parsing and storage — is production code; only the two queries are
/// replaced. A regression uses this to prove the warm-up runs both queries and
/// the matched consumer runs neither.
///
/// # Errors
///
/// As [`resolve_live`], and `queries`' own errors.
pub(in crate::preparation) fn resolve_live_with(
    environment: &nested_cargo::NestedCargoEnv,
    budget: Budget,
    queries: &mut dyn GraphQueries,
) -> Result<FixtureGraph> {
    // The regression seam witnesses a live resolution rather than a cache hit;
    // it sits at this composition boundary, not inside either query.
    if let Some(error) = super::super::closure::seam_refusal(environment, "graph") {
        return Err(error);
    }
    let closure_bound = budget
        .deadline
        .cap(budget.query_limit, "the fixture dependency closure")?;
    let closure = queries.closure(environment, closure_bound)?;
    let metadata_bound = budget
        .deadline
        .cap(budget.query_limit, "`cargo metadata` for the fixture")?;
    let metadata_json = queries.metadata(environment, metadata_bound)?;
    let selection = record::target_selection(environment, budget.deadline)?;
    Ok(FixtureGraph {
        closure,
        metadata_json,
        targets: selection.targets,
        host: selection.host,
        host_cfg: selection.host_cfg,
    })
}

/// Build the `cargo metadata` command in the fixture build's environment.
///
/// Split out from [`metadata`] so the command's arguments and environment can
/// be asserted without spawning Cargo. The child starts from an empty
/// environment and receives exactly the filtered fixture environment, so a
/// `CARGO_HOME`, registry setting or offline flag the build is given also
/// applies to this query.
pub(super) fn metadata_command(
    environment: &nested_cargo::NestedCargoEnv,
    fixture: &Path,
) -> std::process::Command {
    let mut command = cargo_metadata::MetadataCommand::new();
    command
        // The same Cargo the fixture build runs: a PATH lookup could select a
        // different toolchain from the one that resolves the build's graph.
        .cargo_path(env!("CARGO"))
        .manifest_path(fixture.join("Cargo.toml"))
        .current_dir(fixture)
        // The fixture commits its lockfile, so resolution needs no registry.
        // `--offline` keeps a registry hiccup from reading as a broken graph.
        .other_options(vec!["--locked".to_owned(), "--offline".to_owned()]);
    let mut cargo = command.cargo_command();
    environment.apply_to(&mut cargo);
    cargo
}

/// Resolve the fixture's metadata with one bounded Cargo query.
///
/// Returns the JSON object Cargo printed, with any leading diagnostic lines
/// skipped. Parsing is left to the reader, so the record carries exactly the
/// evidence Cargo produced.
///
/// # Errors
///
/// Returns the spawn or timeout error from the bounded runner, the failure
/// output when Cargo exits non-zero, and an error when no JSON object was
/// printed.
fn metadata(environment: &nested_cargo::NestedCargoEnv, timeout: Duration) -> Result<String> {
    let fixture = fixture_dir();
    let mut command = metadata_command(environment, &fixture);
    let capture = nested_cargo::run_bounded_capture(&mut command, timeout, usize::MAX)
        .wrap_err_with(|| format!("resolving the fixture metadata in {}", fixture.display()))?;
    let combined = || {
        format!(
            "stdout ({}):\n{}\nstderr ({}):\n{}",
            capture.stdout().terminal_description(),
            String::from_utf8_lossy(capture.stdout().bytes()),
            capture.stderr().terminal_description(),
            String::from_utf8_lossy(capture.stderr().bytes()),
        )
    };
    let Some(status) = capture.child().exit_status() else {
        return Err(eyre::eyre!(
            "`cargo metadata` did not exit for the CLI fixture:\n{}\n{COLD_CACHE_REMEDY}",
            combined()
        ));
    };
    if !status.success() {
        return Err(eyre::eyre!(
            "`cargo metadata` failed for the CLI fixture:\n{}\n{COLD_CACHE_REMEDY}",
            combined()
        ));
    }
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(eyre::eyre!(
            "`cargo metadata` for the CLI fixture produced incomplete stdout ({}):\n{}\n{COLD_CACHE_REMEDY}",
            capture.stdout().terminal_description(),
            combined()
        ));
    };
    let stdout = String::from_utf8_lossy(stdout);
    let json = stdout
        .lines()
        .find(|line| line.starts_with('{'))
        .ok_or_else(|| {
            eyre::eyre!("`cargo metadata` for the CLI fixture printed no JSON object")
        })?;
    Ok(json.to_owned())
}
