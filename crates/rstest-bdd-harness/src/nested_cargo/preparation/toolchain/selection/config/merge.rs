//! Merging the effective configuration files into what the probe uses.
//!
//! The discovery walk in `input_hash::config` yields the files Cargo reads,
//! nearest first. This module folds them into the two facts the probe needs:
//! the compiler `build.rustc` selects and the `[env]` values Cargo applies to
//! its `rustc -vV` invocation.
//!
//! Cargo merges configuration tables *recursively* before it reads any entry,
//! so `[env]` is merged as data rather than per key: a nearer file that sets
//! only `value` keeps an ancestor's `force` or `relative`, and a scalar keeps
//! the nearer file's value. Cargo also refuses to merge a table or array with
//! a scalar, so the probe refuses such a pair rather than choosing a file to
//! believe. The parsing stays in [`super`]; this module owns only the merge
//! rules and the interpretation of the merged table.

use std::{
    collections::{BTreeMap, btree_map::Entry},
    io,
    path::{Path, PathBuf},
};

use toml::Value;

use super::{
    super::resolve_config_compiler_path,
    ConfigEntry,
    Configuration,
    DISALLOWED_ENV_KEYS,
    config_anchor,
    config_entry_in,
    environment::environment_setting,
    invalid_data,
    unsupported_key,
};
use crate::nested_cargo::NestedCargoEnv;

/// Merge the effective files, nearest first, into the facts the probe needs.
///
/// # Errors
///
/// Returns the read or parse error of any file, a `build.rustc` or `[env]`
/// shape Cargo cannot merge, or a disallowed `[env]` key.
pub(super) fn merged_configuration(
    configs: Vec<PathBuf>,
    child: &NestedCargoEnv,
) -> io::Result<Configuration> {
    let mut merged = MergedConfiguration::default();
    for config in configs {
        merged.add(&config)?;
    }
    merged.finish(child)
}

/// The parts of the configuration hierarchy the probe uses, as merged so far.
#[derive(Default)]
struct MergedConfiguration {
    /// The compiler the nearest `build.rustc` selects, if any file sets it.
    compiler: Option<PathBuf>,
    /// The `[env]` table as Cargo merges it, by key.
    environment: BTreeMap<String, MergedEnvValue>,
}

/// One `[env]` entry accumulated across files.
struct MergedEnvValue {
    /// The merged TOML value.
    value: Value,
    /// The nearest configuration file that defines the entry.
    ///
    /// Cargo keeps the merged entry table's definition, the nearer file's,
    /// and resolves a relative value against that definition's root.
    source: PathBuf,
}

impl MergedConfiguration {
    /// Contribute one configuration file.
    ///
    /// Files arrive nearest first, so an existing compiler or an existing
    /// `[env]` leaf belongs to a file Cargo prefers and is kept.
    ///
    /// # Errors
    ///
    /// As [`config_entry_in`] and [`merge_env_value`].
    fn add(&mut self, config: &Path) -> io::Result<()> {
        let ConfigEntry { rustc, environment } = config_entry_in(config)?;
        // Only the winning value is type-checked. Cargo merges the hierarchy
        // before it reads `build.rustc`, so a boolean in a farther file that a
        // nearer string overrides never reaches the deserializer.
        if self.compiler.is_none()
            && let Some(configured) = rustc
        {
            let configured = configured.as_str().ok_or_else(|| {
                invalid_data(format!(
                    "`build.rustc` in Cargo configuration {} must be a string",
                    config.display()
                ))
            })?;
            self.compiler = Some(resolve_config_compiler_path(
                configured.as_ref(),
                config_anchor(config),
            ));
        }
        for (key, incoming) in environment.unwrap_or_default() {
            self.merge_environment(key, incoming, config)?;
        }
        Ok(())
    }

    /// Merge one farther file's `[env]` entry into the nearer value.
    ///
    /// # Errors
    ///
    /// As [`merge_env_value`].
    fn merge_environment(&mut self, key: String, incoming: Value, config: &Path) -> io::Result<()> {
        match self.environment.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(MergedEnvValue {
                    value: incoming,
                    source: config.to_path_buf(),
                });
                Ok(())
            }
            Entry::Occupied(mut entry) => {
                let key = entry.key().clone();
                let merged = entry.get_mut();
                let origin = Incoming {
                    key: &key,
                    source: config,
                };
                merge_env_value(&origin, &mut merged.value, incoming)
            }
        }
    }

    /// Refuse the keys Cargo refuses, then hand over the merged facts.
    ///
    /// Each entry is interpreted under the child's typed overrides only after
    /// the whole hierarchy is merged, because a whole-entry override replaces
    /// the file's shape before Cargo reads it.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidData`] when an `[env]` key is one Cargo
    /// will not set, or when a merged entry has a shape the probe cannot
    /// interpret.
    fn finish(self, child: &NestedCargoEnv) -> io::Result<Configuration> {
        let mut environment = BTreeMap::new();
        for (key, merged) in self.environment {
            if DISALLOWED_ENV_KEYS.contains(&key.as_str()) {
                return Err(unsupported_key(&key));
            }
            let setting = environment_setting(&key, &merged.value, &merged.source, child)?;
            environment.insert(key, setting);
        }
        Ok(Configuration {
            compiler: self.compiler,
            environment,
        })
    }
}

/// Where an incoming value came from, threaded through the merge.
struct Incoming<'a> {
    /// The `[env]` key being merged, for diagnostics.
    key: &'a str,
    /// The configuration file the incoming value came from.
    source: &'a Path,
}

/// Merge a farther file's value into the nearer value Cargo keeps.
///
/// Tables merge field by field, so an ancestor's `force` or `relative`
/// survives a nearer file that sets only `value`. Arrays join, as Cargo joins
/// them; an `[env]` entry cannot be an array, so interpretation refuses it
/// afterwards. Two scalars keep the nearer value. Any other pairing of a
/// container with a scalar is a merge error, which is how Cargo refuses the
/// configuration; guessing would identify a compiler under an environment the
/// build will never run.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when the values cannot be merged.
fn merge_env_value(origin: &Incoming<'_>, old: &mut Value, incoming: Value) -> io::Result<()> {
    match (old, incoming) {
        (Value::Table(old_table), Value::Table(new_table)) => {
            for (field, value) in new_table {
                if let Some(existing) = old_table.get_mut(&field) {
                    merge_env_value(origin, existing, value)?;
                } else {
                    old_table.insert(field, value);
                }
            }
            Ok(())
        }
        (Value::Array(old_items), Value::Array(new_items)) => {
            old_items.extend(new_items);
            Ok(())
        }
        (old, new) if is_container(old) || is_container(&new) => {
            Err(merge_conflict(origin, old, &new))
        }
        _ => Ok(()),
    }
}

/// Whether Cargo treats `value` as a container for merge purposes.
fn is_container(value: &Value) -> bool { matches!(value, Value::Table(_) | Value::Array(_)) }

/// The error for an `[env]` pair Cargo refuses to merge.
fn merge_conflict(origin: &Incoming<'_>, old: &Value, incoming: &Value) -> io::Error {
    invalid_data(format!(
        "cannot merge `env.{}`: Cargo configuration {} sets a {}, which cannot be merged with \
         the {} already configured; Cargo refuses to merge a table or array with a scalar",
        origin.key,
        origin.source.display(),
        incoming.type_str(),
        old.type_str()
    ))
}
