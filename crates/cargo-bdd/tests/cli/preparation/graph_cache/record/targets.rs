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

/// The variable that selects the target the graph queries resolve for.
const CARGO_BUILD_TARGET_KEY: &str = "CARGO_BUILD_TARGET";

/// Where the effective target list came from.
///
/// The source is part of the admission key's target column, so the same values
/// named by the environment and by configuration still compose different keys.
pub(in crate::preparation) enum ConfiguredTarget {
    /// `CARGO_BUILD_TARGET` named the targets.
    Environment(Vec<String>),
    /// A discovered `build.target` named the targets.
    Configuration(Vec<String>),
}

impl ConfiguredTarget {
    /// The configured target values, in order.
    pub(in crate::preparation) fn values(&self) -> &[String] {
        match self {
            Self::Environment(values) | Self::Configuration(values) => values,
        }
    }

    /// Describe the source and values for the admission key.
    ///
    /// The unit separator cannot appear in a target triple or path, and
    /// [`compose_key`](super::super::record::compose_key) escapes the column
    /// separators, so no value can forge a different selection.
    pub(in crate::preparation) fn describe(&self) -> String {
        let (source, values) = match self {
            Self::Environment(values) => ("env", values),
            Self::Configuration(values) => ("config", values),
        };
        format!("{source}:{}", values.join("\u{1f}"))
    }
}

/// The effective target list the graph queries resolve for.
///
/// `CARGO_BUILD_TARGET` overrides `build.target`, as Cargo's configuration
/// environment overrides do. An environment value is parsed as a TOML list
/// where it is one, so `CARGO_BUILD_TARGET='["a", "b"]'` names two targets just
/// as Cargo reads it. Without either source, Cargo builds for the host, which
/// the caller represents as no configured target.
///
/// # Errors
///
/// Returns the configuration discovery error, and a configuration that cannot
/// be read or parsed.
pub(in crate::preparation) fn effective_target(
    environment: &nested_cargo::NestedCargoEnv,
) -> Result<Option<ConfiguredTarget>> {
    if let Some(value) = environment.get(CARGO_BUILD_TARGET_KEY) {
        return Ok(Some(ConfiguredTarget::Environment(environment_values(
            &value.to_string_lossy(),
        ))));
    }
    Ok(configured_targets(
        &crate::workspace_root(),
        &super::super::super::fixture_dir(),
    )?
    .map(ConfiguredTarget::Configuration))
}

/// The target values an environment variable names.
///
/// Cargo reads configuration environment values as TOML first and as a string
/// second; a list value therefore names several targets.
fn environment_values(value: &str) -> Vec<String> {
    // A bare value is not a TOML document, so wrap it in one before parsing;
    // a triple or a path then fails to parse and is kept verbatim.
    let document = format!("target = {value}");
    let Ok(parsed) = toml::from_str::<toml::Value>(&document) else {
        return vec![value.to_owned()];
    };
    match parsed.get("target") {
        Some(toml::Value::Array(values)) => values
            .iter()
            .filter_map(toml::Value::as_str)
            .map(str::to_owned)
            .collect(),
        Some(toml::Value::String(value)) => vec![value.clone()],
        _ => vec![value.to_owned()],
    }
}

/// The effective `build.target` list named by the discovered configuration.
///
/// The nearest configuration that names a target wins, matching Cargo's merge
/// order, and every value it lists is returned. A config-relative
/// specification is resolved against the parent of the configuration's
/// `.cargo` directory, which is Cargo's rule for config-relative paths.
///
/// # Errors
///
/// Returns the configuration discovery error, and a configuration that cannot
/// be read or parsed.
fn configured_targets(walk_root: &Path, working_directory: &Path) -> Result<Option<Vec<String>>> {
    let configs = nested_cargo::cargo_config_inputs_from(walk_root, working_directory)?;
    let mut merged: Option<(Vec<(PathBuf, String)>, bool)> = None;
    // Cargo merges the hierarchy from the lowest-precedence file upwards: a
    // higher layer of another shape replaces the value, and two arrays are
    // joined with the higher-precedence entries first.
    for config in configs.iter().rev() {
        let value = read_configuration(config)?;
        let Some(target) = value.get("build").and_then(|build| build.get("target")) else {
            continue;
        };
        let is_array = matches!(target, toml::Value::Array(_));
        let entries: Vec<(PathBuf, String)> = target_values(target)
            .into_iter()
            .map(|value| (config.clone(), value.to_owned()))
            .collect();
        merged = match merged {
            Some((existing, true)) if is_array => {
                let mut joined = entries;
                joined.extend(existing);
                Some((joined, true))
            }
            None | Some(_) => Some((entries, is_array)),
        };
    }
    Ok(merged.map(|(entries, _)| {
        entries
            .into_iter()
            .map(|(config, value)| resolve_target(&config, &value))
            .collect()
    }))
}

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

/// Read and parse one discovered Cargo configuration.
fn read_configuration(path: &Path) -> Result<toml::Value> {
    let text = std::fs::read_to_string(path)
        .wrap_err_with(|| format!("reading Cargo configuration {}", path.display()))?;
    toml::from_str(&text)
        .wrap_err_with(|| format!("parsing Cargo configuration {}", path.display()))
}

/// Resolve a config-relative target specification to its absolute path.
fn resolve_target(config: &Path, target: &str) -> String {
    let target = target.trim();
    // Cargo treats only a `.json` value as a specification; anything else is
    // a target triple that names no file.
    if !is_specification(target) {
        return target.to_owned();
    }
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
            let specification = specification.trim();
            if !is_specification(specification) {
                continue;
            }
            if let Some(resolved) = existing_specification(config, specification) {
                hashes.push(nested_cargo::input_hash(&[resolved])?);
            }
        }
    }
    hashes.sort();
    hashes.dedup();
    Ok(hashes.join(","))
}

/// The specification file `value` names for the configuration at `config`.
///
/// Cargo resolves a config-relative path from the parent of the directory
/// holding the configuration, two levels above the file.
fn existing_specification(config: &Path, value: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    let base = config.parent().and_then(Path::parent);
    let resolved = match (path.is_absolute(), base) {
        (true, _) | (false, None) => path.to_path_buf(),
        (false, Some(base)) => base.join(path),
    };
    resolved.is_file().then_some(resolved)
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

    use std::ffi::OsString;

    use rstest_bdd_harness::nested_cargo;

    use super::{ConfiguredTarget, configured_targets, effective_target};

    /// A scratch configuration naming `build.target`.
    fn scratch_config(value: &str) -> eyre::Result<tempfile::TempDir> {
        let scratch = tempfile::tempdir()?;
        let cargo = scratch.path().join(".cargo");
        std::fs::create_dir_all(&cargo)?;
        std::fs::write(cargo.join("config.toml"), value)?;
        Ok(scratch)
    }

    #[test]
    fn the_configured_target_is_discovered() -> eyre::Result<()> {
        let scratch = scratch_config("build.target = \"aarch64-unknown-linux-gnu\"\n")?;
        let target = configured_targets(scratch.path(), scratch.path())?;
        assert_eq!(
            target.as_deref(),
            Some(&["aarch64-unknown-linux-gnu".to_owned()][..]),
            "the nearest configuration's build.target must be selected"
        );
        Ok(())
    }

    #[test]
    fn every_configured_target_in_an_array_is_returned() -> eyre::Result<()> {
        let scratch = scratch_config(
            "build.target = [\"x86_64-unknown-linux-gnu\", \"aarch64-unknown-linux-gnu\"]\n",
        )?;
        let targets = configured_targets(scratch.path(), scratch.path())?;
        assert_eq!(
            targets.as_deref(),
            Some(
                &[
                    "x86_64-unknown-linux-gnu".to_owned(),
                    "aarch64-unknown-linux-gnu".to_owned(),
                ][..]
            ),
            "a target array must be resolved in full, not reduced to its first entry"
        );
        Ok(())
    }

    #[test]
    fn a_config_relative_specification_is_resolved() -> eyre::Result<()> {
        let scratch = scratch_config("build.target = \"target.json\"\n")?;
        std::fs::write(scratch.path().join("target.json"), "{}")?;
        let target = configured_targets(scratch.path(), scratch.path())?;
        let resolved = target
            .as_deref()
            .and_then(|values| values.first())
            .ok_or_else(|| eyre::eyre!("the specification must resolve"))?;
        // The discovered configuration path is canonicalized by the harness,
        // which yields a `\\?\` verbatim path on Windows, so compare the
        // canonical forms rather than the temporary directory's spelling.
        assert_eq!(
            std::fs::canonicalize(resolved)?,
            std::fs::canonicalize(scratch.path().join("target.json"))?,
            "a relative specification must be resolved from the config root"
        );
        Ok(())
    }

    #[test]
    fn arrays_from_two_configurations_are_joined() -> eyre::Result<()> {
        let scratch = tempfile::tempdir()?;
        let root_cargo = scratch.path().join(".cargo");
        std::fs::create_dir_all(&root_cargo)?;
        std::fs::write(
            root_cargo.join("config.toml"),
            "build.target = [\"x86_64-unknown-linux-gnu\"]\n",
        )?;
        let child = scratch.path().join("child");
        let child_cargo = child.join(".cargo");
        std::fs::create_dir_all(&child_cargo)?;
        std::fs::write(
            child_cargo.join("config.toml"),
            "build.target = [\"aarch64-unknown-linux-gnu\"]\n",
        )?;
        let targets = configured_targets(scratch.path(), &child)?;
        assert_eq!(
            targets.as_deref(),
            Some(
                &[
                    "aarch64-unknown-linux-gnu".to_owned(),
                    "x86_64-unknown-linux-gnu".to_owned(),
                ][..]
            ),
            "arrays joined across the hierarchy must keep the higher-precedence entries first"
        );
        Ok(())
    }

    #[test]
    fn an_environment_target_overrides_configuration() -> eyre::Result<()> {
        let environment = nested_cargo::env_from_vars(
            vec![(
                OsString::from("CARGO_BUILD_TARGET"),
                OsString::from("[\"x86_64-unknown-linux-gnu\", \"aarch64-unknown-linux-gnu\"]"),
            )],
            Some(std::path::Path::new("/fixture-target")),
            nested_cargo::ProfileDestination::Caller,
        )?;
        let configured = effective_target(&environment)?;
        let Some(ConfiguredTarget::Environment(values)) = configured else {
            return Err(eyre::eyre!(
                "an environment target must take precedence over configuration"
            ));
        };
        assert_eq!(
            values,
            vec![
                "x86_64-unknown-linux-gnu".to_owned(),
                "aarch64-unknown-linux-gnu".to_owned(),
            ],
            "a TOML list in the environment must name every target"
        );
        Ok(())
    }
}
