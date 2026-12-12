//! Merging the effective configuration files into what the probe uses.
//!
//! The discovery walk in `input_hash::config` yields the files Cargo reads,
//! nearest first. This module folds them into the two facts the probe needs:
//! the compiler `build.rustc` selects and the `[env]` values Cargo applies to
//! its `rustc -vV` invocation. The parsing stays in [`super`]; this module owns
//! only the merge rules, which are Cargo's: a nearer file wins a key an
//! ancestor also sets, and the keys Cargo refuses to set from `[env]` are
//! errors rather than silently ignored values.

use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use super::{
    super::resolve_config_compiler_path,
    ConfigEntry,
    Configuration,
    DISALLOWED_ENV_KEYS,
    EnvironmentSetting,
    config_anchor,
    config_entry_in,
    unsupported_key,
};

/// Merge the effective files, nearest first, into the facts the probe needs.
///
/// # Errors
///
/// Returns the read or parse error of any file, an invalid `build.rustc` or
/// `[env]` shape, or a disallowed `[env]` key.
pub(super) fn merged_configuration(configs: Vec<PathBuf>) -> io::Result<Configuration> {
    let mut merged = MergedConfiguration::default();
    for config in configs {
        merged.add(&config)?;
    }
    merged.finish()
}

/// The parts of the configuration hierarchy the probe uses, as merged so far.
#[derive(Default)]
struct MergedConfiguration {
    /// The compiler the nearest `build.rustc` selects, if any file sets it.
    compiler: Option<PathBuf>,
    /// The `[env]` values of the nearest file to name each key.
    environment: BTreeMap<String, EnvironmentSetting>,
}

impl MergedConfiguration {
    /// Contribute one configuration file.
    ///
    /// Files arrive nearest first, so a key already present belongs to a file
    /// Cargo prefers and is left alone.
    ///
    /// # Errors
    ///
    /// As [`config_entry_in`].
    fn add(&mut self, config: &Path) -> io::Result<()> {
        let ConfigEntry { rustc, environment } = config_entry_in(config)?;
        if let Some(configured) = rustc
            && self.compiler.is_none()
        {
            self.compiler = Some(resolve_config_compiler_path(
                &configured,
                config_anchor(config),
            ));
        }
        for (key, setting) in environment {
            self.environment.entry(key).or_insert(setting);
        }
        Ok(())
    }

    /// Refuse the keys Cargo refuses, then hand over the merged facts.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidData`] when an `[env]` key is one Cargo
    /// will not set.
    fn finish(self) -> io::Result<Configuration> {
        if let Some(key) = DISALLOWED_ENV_KEYS
            .iter()
            .find(|key| self.environment.contains_key(**key))
        {
            return Err(unsupported_key(key));
        }
        Ok(Configuration {
            compiler: self.compiler,
            environment: self.environment,
        })
    }
}
