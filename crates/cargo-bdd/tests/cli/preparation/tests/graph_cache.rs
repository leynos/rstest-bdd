//! Admission, staleness and diagnostics for the cached fixture graph.
//!
//! Every case here drives the production functions: the record is written and
//! read through `store` and `load`, the admission decision goes through
//! `load_or_resolve`, and the live resolver is always injected so no case
//! spawns a package-resolving Cargo. That is the property the cache exists to
//! provide, so the tests must not reintroduce the dependency they are proving
//! unnecessary.
//!
//! The shared scratch directory and graph fixtures live here; the cases are
//! grouped by concern in the `admission` and `key` submodules.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::fixture;
use rstest_bdd_harness::nested_cargo;

use super::{super::budget::Inputs, FixtureGraph, record::GRAPH_FILE};

#[path = "graph_cache/admission.rs"]
mod admission;
#[path = "graph_cache/key.rs"]
mod key;

/// A fallible scratch directory shared by the cases.
///
/// A fixture rather than a `#[test]`-local `tempfile::tempdir()` so the
/// directory's ownership and every temporary failure have one home. The
/// fixture returns the result rather than unwrapping it: a fixture is
/// arrangement, not a test verdict.
#[fixture]
fn scratch() -> std::io::Result<tempfile::TempDir> {
    // The comment keeps rustfmt's `fn_single_line` from collapsing the body,
    // which `#[fixture]` expansion then rejects as unnecessary braces.
    tempfile::tempdir()
}

/// The scratch directory as the UTF-8 path the record I/O takes.
///
/// # Errors
///
/// Returns an error when the temporary path is not valid UTF-8.
fn fixture_root(scratch: &tempfile::TempDir) -> eyre::Result<&Utf8Path> {
    Utf8Path::from_path(scratch.path())
        .ok_or_else(|| eyre::eyre!("the temporary directory path must be valid UTF-8"))
}

/// A graph with the given closure and placeholder metadata.
fn graph(closure: &[&str]) -> FixtureGraph {
    FixtureGraph {
        closure: closure.iter().map(|name| (*name).to_owned()).collect(),
        metadata_json: "{\"packages\":[]}".to_owned(),
    }
}

/// The closure's names, for comparison with a literal.
fn names(graph: &FixtureGraph) -> Vec<&str> { graph.closure().iter().map(String::as_str).collect() }

/// Write raw bytes as the record, bypassing [`store`]'s valid encoding.
///
/// # Errors
///
/// Returns the error from opening the scratch directory or writing the file.
fn write_raw(scratch: &tempfile::TempDir, contents: &[u8]) -> eyre::Result<()> {
    let directory = Dir::open_ambient_dir(fixture_root(scratch)?, ambient_authority())?;
    directory.write(GRAPH_FILE, contents)?;
    Ok(())
}

/// The family inputs with the given target selection.
///
/// # Errors
///
/// As [`nested_cargo::env_from_vars`].
fn inputs_with_target(target: Option<&str>) -> eyre::Result<Inputs> {
    let mut variables: Vec<(OsString, OsString)> = Vec::new();
    if let Some(target) = target {
        variables.push((OsString::from("CARGO_BUILD_TARGET"), OsString::from(target)));
    }
    let environment = nested_cargo::env_from_vars(
        variables,
        Some(Path::new("/fixture-target")),
        nested_cargo::ProfileDestination::Caller,
    )?;
    Ok((
        environment,
        PathBuf::from("/fixture-target"),
        "inputs".to_owned(),
    ))
}
