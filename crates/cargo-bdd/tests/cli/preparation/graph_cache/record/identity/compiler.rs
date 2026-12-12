//! Selecting the compiler from Cargo's effective configuration.
//!
//! `build.rustc` is read from the configuration file Cargo actually reads:
//! when a directory holds both `.cargo/config` and `.cargo/config.toml`, only
//! the extensionless file applies. The value is resolved from the directory
//! above the configuration's `.cargo`, and a bare program name is kept as a
//! `PATH` lookup.

use std::path::{Path, PathBuf};

use eyre::{Context, Result};

use super::{super::targets::effective_configurations, names_a_location};

/// The compiler named by the configuration files Cargo actually reads.
///
/// Discovery returns both `.cargo/config` and `.cargo/config.toml` when a
/// directory holds both, but Cargo reads only the extensionless file, so the
/// probe must consult the same file Cargo does.
///
/// # Errors
///
/// Returns the read or parse error for a configuration.
pub(super) fn configured_compiler_from(configs: &[PathBuf]) -> Result<Option<PathBuf>> {
    for config in effective_configurations(configs) {
        let text = std::fs::read_to_string(config)
            .wrap_err_with(|| format!("reading Cargo configuration {}", config.display()))?;
        let value: toml::Value = toml::from_str(&text)
            .wrap_err_with(|| format!("parsing Cargo configuration {}", config.display()))?;
        let Some(configured) = value
            .get("build")
            .and_then(|build| build.get("rustc"))
            .and_then(toml::Value::as_str)
        else {
            continue;
        };
        let path = Path::new(configured);
        return Ok(Some(if path.is_absolute() || !names_a_location(path) {
            path.to_path_buf()
        } else {
            let Some(base) = config.parent().and_then(Path::parent) else {
                continue;
            };
            base.join(path)
        }));
    }
    Ok(None)
}
