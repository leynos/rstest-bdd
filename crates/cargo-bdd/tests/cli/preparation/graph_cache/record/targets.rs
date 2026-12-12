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
        let text = std::fs::read_to_string(config)
            .wrap_err_with(|| format!("reading Cargo configuration {}", config.display()))?;
        let value: toml::Value = toml::from_str(&text)
            .wrap_err_with(|| format!("parsing Cargo configuration {}", config.display()))?;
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
