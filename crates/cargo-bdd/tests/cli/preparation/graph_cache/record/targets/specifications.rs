//! Hashing the target specifications a selection names.
//!
//! A `.json` value names a file directly; a bare custom target can resolve
//! through `RUST_TARGET_PATH`, where rustc looks for `<name>.json`. Either
//! file's contents must reach the admission key, because editing it changes
//! the graph without changing the configured value.

use std::path::{Path, PathBuf};

use eyre::Result;
use rstest_bdd_harness::nested_cargo;

use super::{configured_targets, merge_configurations};

/// Whether a configured value names a target specification.
///
/// Cargo treats a value ending in `.json` as a specification and everything
/// else as a target triple. The comparison follows the platform's file-name
/// case rules rather than the value's exact spelling.
pub(in crate::preparation) fn is_specification(value: &str) -> bool {
    Path::new(value)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
}

/// Hash the specification files `values` name.
///
/// A value that names no file contributes nothing; a target triple names no
/// file either.
///
/// # Errors
///
/// Returns the hash error for a specification that cannot be read.
pub(in crate::preparation) fn specification_hashes_of(
    environment: &nested_cargo::NestedCargoEnv,
    values: &[String],
) -> Result<String> {
    specification_hashes_in(
        environment,
        values,
        &super::super::super::super::fixture_dir(),
    )
}

/// [`specification_hashes_of`] with the command's working directory supplied.
///
/// Rustc resolves a relative `RUST_TARGET_PATH` entry against the directory
/// the command runs in, which for both graph queries and the cfg probe is the
/// fixture directory.
pub(super) fn specification_hashes_in(
    environment: &nested_cargo::NestedCargoEnv,
    values: &[String],
    working_directory: &Path,
) -> Result<String> {
    let mut hashes = Vec::new();
    for value in values {
        if let Some(path) = specification_file(environment, value, working_directory) {
            hashes.push(nested_cargo::input_hash(&[path])?);
        }
    }
    hashes.sort();
    hashes.dedup();
    Ok(hashes.join(","))
}

/// The specification file `value` names, if one can be found.
///
/// A `.json` value names a file directly. A bare target name can resolve
/// through `RUST_TARGET_PATH`, where rustc looks for `<name>.json`; editing
/// that file changes the graph without changing the configured value.
fn specification_file(
    environment: &nested_cargo::NestedCargoEnv,
    value: &str,
    working_directory: &Path,
) -> Option<PathBuf> {
    let value = value.trim();
    if is_specification(value) {
        let path = PathBuf::from(value);
        return path.is_file().then_some(path);
    }
    let search = environment.get("RUST_TARGET_PATH")?;
    std::env::split_paths(&search)
        .map(|directory| {
            if directory.is_absolute() {
                directory
            } else {
                working_directory.join(directory)
            }
        })
        .map(|directory| directory.join(format!("{value}.json")))
        .find(|candidate| candidate.is_file())
}

/// Hash the target specifications named by the discovered configuration.
///
/// # Errors
///
/// Returns the discovery, read, parse or hash error.
pub(in crate::preparation) fn configuration_specifications(
    environment: &nested_cargo::NestedCargoEnv,
    walk_root: &Path,
    working_directory: &Path,
) -> Result<String> {
    let merged = configured_targets(walk_root, working_directory)?;
    let values = merged.map_or_else(Vec::new, |targets| targets.resolved_values());
    specification_hashes_of(environment, &values)
}

/// Hash the target specifications named by `configs`.
///
/// # Errors
///
/// Returns the read error for a configuration or specification, the parse
/// error for an invalid configuration, and the hash error.
pub(in crate::preparation) fn specification_hashes(
    environment: &nested_cargo::NestedCargoEnv,
    configs: &[PathBuf],
) -> Result<String> {
    let merged = merge_configurations(configs)?;
    let values = merged.map_or_else(Vec::new, |targets| targets.resolved_values());
    specification_hashes_of(environment, &values)
}
