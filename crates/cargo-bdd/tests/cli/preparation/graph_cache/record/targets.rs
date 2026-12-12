//! Target specifications selected through Cargo configuration.
//!
//! `build.target` may name a target-specification file instead of a triple.
//! The configuration file itself is already hashed, but editing the referenced
//! file in place changes the resolved graph without changing the
//! configuration. Each discovered configuration is therefore parsed and every
//! existing specification it names is hashed into the graph key.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use eyre::{Context, Result};
use rstest_bdd_harness::nested_cargo;

/// The variable that selects the target the graph queries resolve for.
const CARGO_BUILD_TARGET_KEY: &str = "CARGO_BUILD_TARGET";

/// Where the effective target values came from.
#[derive(Clone, Copy)]
enum TargetSource {
    /// Only `CARGO_BUILD_TARGET` named them.
    Environment,
    /// Only Cargo configuration named them.
    Configuration,
    /// An environment value was merged into a configuration array.
    ConfigurationAndEnvironment,
}

/// The effective target values, resolved as Cargo resolves them.
///
/// Every specification a configuration list names is resolved against the
/// configuration that defined the merged list, which is what Cargo's schema
/// does; an environment-only value is resolved against the query's working
/// directory.
pub(in crate::preparation) struct ConfiguredTarget {
    /// Which source named the targets.
    source: TargetSource,
    /// The resolved values, in Cargo's order: lower precedence first.
    values: Vec<String>,
}

impl ConfiguredTarget {
    /// Build a target set from values named by `source`.
    fn new(source: TargetSource, root: &Path, values: impl IntoIterator<Item = String>) -> Self {
        let values = values
            .into_iter()
            .map(|value| resolve_specification(root, value))
            .collect();
        Self { source, values }
    }

    /// The resolved target values, in order.
    pub(in crate::preparation) fn values(&self) -> &[String] { &self.values }

    /// Describe the source and values for the admission key.
    ///
    /// The unit separator cannot appear in a target triple or path, and
    /// [`compose_key`](super::super::record::compose_key) escapes the column
    /// separators, so no value can forge a different selection.
    pub(in crate::preparation) fn describe(&self) -> String {
        let source = match self.source {
            TargetSource::Environment => "env",
            TargetSource::Configuration => "config",
            TargetSource::ConfigurationAndEnvironment => "config+env",
        };
        format!("{source}:{}", self.values.join("\u{1f}"))
    }
}

/// One merged `build.target` value from Cargo configuration.
enum ConfiguredTargets {
    /// The configuration named a single string.
    One {
        /// The directory relative specifications resolve against.
        root: PathBuf,
        /// The configured value.
        value: String,
    },
    /// The configuration named an array, lower-precedence entries first.
    List {
        /// The directory relative specifications resolve against.
        root: PathBuf,
        /// The values, lowest precedence first.
        values: Vec<String>,
    },
}

impl ConfiguredTargets {
    /// The values with every specification resolved.
    fn resolved_values(&self) -> Vec<String> {
        match self {
            Self::One { root, value } => {
                vec![resolve_specification(root, value.clone())]
            }
            Self::List { root, values } => values
                .iter()
                .cloned()
                .map(|value| resolve_specification(root, value))
                .collect(),
        }
    }
}

/// The effective target list the graph queries resolve for.
///
/// Cargo merges an environment value into a configured array when the
/// configuration defines one; otherwise the environment value replaces the
/// configuration and is a single target, exactly as Cargo's reader does.
/// Without either source, Cargo builds for the host, which the caller
/// represents as no configured target.
///
/// # Errors
///
/// Returns the configuration discovery error, a configuration that cannot be
/// read or parsed, and the shape conflict Cargo refuses to merge.
pub(in crate::preparation) fn effective_target(
    environment: &nested_cargo::NestedCargoEnv,
) -> Result<Option<ConfiguredTarget>> {
    let configured = configured_targets(
        &crate::workspace_root(),
        &super::super::super::fixture_dir(),
    )?;
    let env = environment
        .get(CARGO_BUILD_TARGET_KEY)
        .map(|value| value.to_string_lossy().into_owned());
    Ok(resolve_effective_target(
        configured,
        env,
        &super::super::super::fixture_dir(),
    ))
}

/// Combine a discovered configuration with the environment value Cargo merges.
///
/// `working_directory` is where an environment-only specification resolves,
/// because Cargo's environment definition uses the command's directory for
/// relative paths.
fn resolve_effective_target(
    configured: Option<ConfiguredTargets>,
    env: Option<String>,
    working_directory: &Path,
) -> Option<ConfiguredTarget> {
    match (configured, env) {
        (Some(ConfiguredTargets::List { root, mut values }), Some(env)) => {
            values.extend(env.split_whitespace().map(str::to_owned));
            Some(ConfiguredTarget::new(
                TargetSource::ConfigurationAndEnvironment,
                &root,
                values,
            ))
        }
        (Some(ConfiguredTargets::List { root, values }), None) => Some(ConfiguredTarget::new(
            TargetSource::Configuration,
            &root,
            values,
        )),
        (Some(ConfiguredTargets::One { .. }) | None, Some(env)) => Some(ConfiguredTarget::new(
            TargetSource::Environment,
            working_directory,
            [env],
        )),
        (Some(ConfiguredTargets::One { root, value }), None) => Some(ConfiguredTarget::new(
            TargetSource::Configuration,
            &root,
            [value],
        )),
        (None, None) => None,
    }
}

/// The merged `build.target` value named by the discovered configuration.
///
/// # Errors
///
/// Returns the configuration discovery error, and a configuration that cannot
/// be read or parsed.
fn configured_targets(
    walk_root: &Path,
    working_directory: &Path,
) -> Result<Option<ConfiguredTargets>> {
    let configs = nested_cargo::cargo_config_inputs_from(walk_root, working_directory)?;
    merge_configurations(&configs)
}

/// Merge `build.target` from `configs`, which are in nearest-first order.
///
/// Cargo merges arrays from lower to higher precedence, so every entry from a
/// lower file stays before a higher file's entries, and a merged list is
/// resolved against the highest-precedence file that defined a list.
///
/// # Errors
///
/// Returns the read or parse error for a configuration, and the refusal when
/// two files define `build.target` with different shapes.
fn merge_configurations(configs: &[PathBuf]) -> Result<Option<ConfiguredTargets>> {
    let mut merged = None;
    for config in effective_configurations(configs) {
        let value = read_configuration(config)?;
        let Some(target) = value.get("build").and_then(|build| build.get("target")) else {
            continue;
        };
        merged = merge_layer(merged, target, configuration_root(config))?;
    }
    Ok(merged)
}

/// The configuration files Cargo actually reads.
///
/// A directory may hold both `config` and `config.toml`; Cargo uses the
/// extensionless file alone, so merging both would combine targets Cargo never
/// considers together.
pub(super) fn effective_configurations(configs: &[PathBuf]) -> Vec<&PathBuf> {
    configs
        .iter()
        .filter(|config| {
            if config.file_name() != Some(OsStr::new("config.toml")) {
                return true;
            }
            !config.with_file_name("config").is_file()
        })
        .collect()
}

/// Merge one configuration layer, keeping an already-merged higher layer.
fn merge_layer(
    merged: Option<ConfiguredTargets>,
    target: &toml::Value,
    root: PathBuf,
) -> Result<Option<ConfiguredTargets>> {
    match target {
        toml::Value::String(value) => merge_string(merged, value, root),
        toml::Value::Array(items) => merge_array(merged, items, root),
        _ => Err(eyre::eyre!(
            "`build.target` must be a string or an array of strings"
        )),
    }
}

/// Merge a configured string, which a higher-precedence string beats.
fn merge_string(
    merged: Option<ConfiguredTargets>,
    value: &str,
    root: PathBuf,
) -> Result<Option<ConfiguredTargets>> {
    match merged {
        None => Ok(Some(ConfiguredTargets::One {
            root,
            value: value.to_owned(),
        })),
        Some(ConfiguredTargets::One { .. }) => Ok(merged),
        Some(ConfiguredTargets::List { .. }) => Err(shape_conflict("a string", "an array")),
    }
}

/// Merge a configured array, which joins another array.
fn merge_array(
    merged: Option<ConfiguredTargets>,
    items: &[toml::Value],
    root: PathBuf,
) -> Result<Option<ConfiguredTargets>> {
    let values = items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| eyre::eyre!("`build.target` must contain only strings"))
        })
        .collect::<Result<Vec<_>>>()?;
    match merged {
        None => Ok(Some(ConfiguredTargets::List { root, values })),
        Some(ConfiguredTargets::List {
            root: definition,
            values: existing,
        }) => {
            // The lower-precedence layer's entries come first, as Cargo joins
            // arrays from lower to higher precedence; the merged list keeps the
            // higher layer's definition so every value resolves from it.
            let mut joined = values;
            joined.extend(existing);
            Ok(Some(ConfiguredTargets::List {
                root: definition,
                values: joined,
            }))
        }
        Some(ConfiguredTargets::One { .. }) => Err(shape_conflict("an array", "a string")),
    }
}

/// The refusal for `build.target` shapes Cargo cannot merge.
fn shape_conflict(higher: &str, lower: &str) -> eyre::Report {
    eyre::eyre!(
        concat!(
            "`build.target` is {} in a higher-precedence Cargo configuration and {} in a ",
            "lower-precedence one; Cargo cannot merge them"
        ),
        higher,
        lower
    )
}

/// The directory relative specifications named by `config` resolve against.
fn configuration_root(config: &Path) -> PathBuf {
    config
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| config.to_path_buf(), Path::to_path_buf)
}

/// Resolve a specification value against the definition that named the list.
fn resolve_specification(root: &Path, value: String) -> String {
    if is_specification(&value) {
        root.join(&value).to_string_lossy().into_owned()
    } else {
        value
    }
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

/// Hash the specification files `values` name.
///
/// A value that names no file contributes nothing; a target triple names no
/// file either.
///
/// # Errors
///
/// Returns the hash error for a specification that cannot be read.
pub(in crate::preparation) fn specification_hashes_of(values: &[String]) -> Result<String> {
    let mut hashes = Vec::new();
    for value in values {
        let path = PathBuf::from(value);
        if is_specification(value) && path.is_file() {
            hashes.push(nested_cargo::input_hash(&[path])?);
        }
    }
    hashes.sort();
    hashes.dedup();
    Ok(hashes.join(","))
}

/// Read and parse one discovered Cargo configuration.
fn read_configuration(path: &Path) -> Result<toml::Value> {
    let text = std::fs::read_to_string(path)
        .wrap_err_with(|| format!("reading Cargo configuration {}", path.display()))?;
    toml::from_str(&text)
        .wrap_err_with(|| format!("parsing Cargo configuration {}", path.display()))
}

/// Hash the target specifications named by the discovered configuration.
///
/// # Errors
///
/// Returns the discovery, read, parse or hash error.
pub(in crate::preparation) fn configuration_specifications(
    walk_root: &Path,
    working_directory: &Path,
) -> Result<String> {
    let merged = configured_targets(walk_root, working_directory)?;
    let values = merged.map_or_else(Vec::new, |targets| targets.resolved_values());
    specification_hashes_of(&values)
}

/// Hash the target specifications named by `configs`.
///
/// # Errors
///
/// Returns the read error for a configuration or specification, the parse
/// error for an invalid configuration, and the hash error.
pub(in crate::preparation) fn specification_hashes(configs: &[PathBuf]) -> Result<String> {
    let merged = merge_configurations(configs)?;
    let values = merged.map_or_else(Vec::new, |targets| targets.resolved_values());
    specification_hashes_of(&values)
}

#[cfg(test)]
#[path = "targets/tests.rs"]
mod tests;
