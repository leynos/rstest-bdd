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
};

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
    let closure_bound = budget
        .deadline
        .cap(budget.query_limit, "the fixture dependency closure")?;
    let closure = fixture_dependency_closure(environment, closure_bound)?;
    let metadata_bound = budget
        .deadline
        .cap(budget.query_limit, "`cargo metadata` for the fixture")?;
    let metadata_json = metadata(environment, metadata_bound)?;
    Ok(FixtureGraph {
        closure,
        metadata_json,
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
    let output = nested_cargo::run_bounded_with_timeout(&mut command, timeout)
        .wrap_err_with(|| format!("resolving the fixture metadata in {}", fixture.display()))?;
    if !output.status.success() {
        return Err(eyre::eyre!(
            "`cargo metadata` failed for the CLI fixture:\nstdout:\n{}\nstderr:\n{}\n{COLD_CACHE_REMEDY}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let json = stdout
        .lines()
        .find(|line| line.starts_with('{'))
        .ok_or_else(|| {
            eyre::eyre!("`cargo metadata` for the CLI fixture printed no JSON object")
        })?;
    Ok(json.to_owned())
}
