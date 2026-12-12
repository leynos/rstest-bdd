//! Target specifications selected through Cargo configuration.
//!
//! `build.target` may name a target-specification file instead of a triple.
//! The configuration file itself is already hashed, but editing the referenced
//! file in place changes the resolved graph without changing the
//! configuration. Each discovered configuration is therefore parsed and every
//! existing specification it names is hashed into the graph key.

use std::path::{Path, PathBuf};

use eyre::{Context, Result};
use rstest_bdd_harness::nested_cargo;

/// Hash the specifications named by the discovered Cargo configuration.
///
/// `walk_root` is the workspace whose configuration the family hashes, while
/// `working_directory` is where the graph commands run; both ancestries are
/// walked, and a relative `CARGO_HOME` is resolved against the command's
/// directory, matching Cargo. The family's child environment carries the
/// process's `CARGO_HOME` through, or derives the same `$HOME/.cargo` default,
/// so reading the process's value here names the home the child Cargo
/// consults. A family that injected a different home would have to pass it
/// explicitly.
///
/// # Errors
///
/// Returns the configuration discovery error, a configuration that cannot be
/// read or parsed, and the hash error for a named specification.
pub(in crate::preparation) fn configuration_specifications(
    walk_root: &Path,
    working_directory: &Path,
) -> Result<String> {
    let configs = nested_cargo::cargo_config_inputs_from(walk_root, working_directory)?;
    specification_hashes(&configs)
}

/// The effective `build.target` named by the discovered configuration.
///
/// The nearest configuration that names a target wins, matching Cargo's merge
/// order. A string or the first array entry is returned; the caller resolves a
/// path-valued target against the fixture working directory.
///
/// # Errors
///
/// Returns the configuration discovery error, and a configuration that cannot
/// be read or parsed.
pub(in crate::preparation) fn configured_target(
    walk_root: &Path,
    working_directory: &Path,
) -> Result<Option<String>> {
    let configs = nested_cargo::cargo_config_inputs_from(walk_root, working_directory)?;
    for config in configs {
        let value = read_configuration(&config)?;
        if let Some(target) = build_target(&value) {
            return Ok(Some(resolve_target(&config, target)));
        }
    }
    Ok(None)
}

/// Read and parse one discovered Cargo configuration.
fn read_configuration(path: &Path) -> Result<toml::Value> {
    let text = std::fs::read_to_string(path)
        .wrap_err_with(|| format!("reading Cargo configuration {}", path.display()))?;
    toml::from_str(&text)
        .wrap_err_with(|| format!("parsing Cargo configuration {}", path.display()))
}

/// The first `build.target` value in a parsed configuration.
fn build_target(value: &toml::Value) -> Option<&str> {
    value
        .get("build")
        .and_then(|build| build.get("target"))
        .and_then(|target| target_values(target).into_iter().next())
}

/// Resolve a config-relative target specification to its absolute path.
fn resolve_target(config: &Path, target: &str) -> String {
    let path = Path::new(target);
    let Some(base) = config.parent().and_then(Path::parent) else {
        return target.to_owned();
    };
    if path.is_absolute() {
        return target.to_owned();
    }
    let resolved = base.join(path);
    if resolved.is_file() {
        resolved.to_string_lossy().into_owned()
    } else {
        target.to_owned()
    }
}

/// Hash the target specifications named by `configs`.
///
/// A value that names an existing file is a specification; a target triple
/// names no file and contributes nothing. Paths are resolved against the
/// parent of the configuration's `.cargo` directory, which is Cargo's rule for
/// config-relative values.
///
/// # Errors
///
/// Returns the read error for a configuration or specification that cannot be
/// read, the parse error for an invalid configuration, and the hash error.
pub(in crate::preparation) fn specification_hashes(configs: &[PathBuf]) -> Result<String> {
    let mut hashes = Vec::new();
    for config in configs {
        let value = read_configuration(config)?;
        let Some(target) = value.get("build").and_then(|build| build.get("target")) else {
            continue;
        };
        for specification in target_values(target) {
            let path = Path::new(specification);
            // Cargo resolves a config-relative path from the parent of the
            // directory holding the configuration, two levels above the file.
            let base = config.parent().and_then(Path::parent);
            let resolved = match (path.is_absolute(), base) {
                (true, _) | (false, None) => path.to_path_buf(),
                (false, Some(base)) => base.join(path),
            };
            if resolved.is_file() {
                hashes.push(nested_cargo::input_hash(&[resolved])?);
            }
        }
    }
    hashes.sort();
    hashes.dedup();
    Ok(hashes.join(","))
}

/// The string values `build.target` can hold.
fn target_values(value: &toml::Value) -> Vec<&str> {
    match value {
        toml::Value::String(value) => vec![value.as_str()],
        toml::Value::Array(values) => values.iter().filter_map(toml::Value::as_str).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    //! Configured target discovery.

    use super::configured_target;

    #[test]
    fn the_configured_target_is_discovered() -> eyre::Result<()> {
        let scratch = tempfile::tempdir()?;
        let cargo = scratch.path().join(".cargo");
        std::fs::create_dir_all(&cargo)?;
        std::fs::write(
            cargo.join("config.toml"),
            "build.target = \"aarch64-unknown-linux-gnu\"\n",
        )?;
        let target = configured_target(scratch.path(), scratch.path())?;
        assert_eq!(
            target.as_deref(),
            Some("aarch64-unknown-linux-gnu"),
            "the nearest configuration's build.target must be selected"
        );
        Ok(())
    }

    #[test]
    fn a_config_relative_specification_is_resolved() -> eyre::Result<()> {
        let scratch = tempfile::tempdir()?;
        let cargo = scratch.path().join(".cargo");
        std::fs::create_dir_all(&cargo)?;
        std::fs::write(scratch.path().join("target.json"), "{}")?;
        std::fs::write(
            cargo.join("config.toml"),
            "build.target = \"target.json\"\n",
        )?;
        let target = configured_target(scratch.path(), scratch.path())?;
        assert_eq!(
            target.as_deref(),
            Some(
                scratch
                    .path()
                    .join("target.json")
                    .to_string_lossy()
                    .as_ref()
            ),
            "a relative specification must be resolved from the config root"
        );
        Ok(())
    }
}
