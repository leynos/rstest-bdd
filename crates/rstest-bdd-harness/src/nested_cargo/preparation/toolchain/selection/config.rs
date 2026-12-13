//! Cargo's configuration as the probe reads it.
//!
//! Cargo loads every applicable configuration file and merges it before it
//! starts a build. The probe must read the same files: `build.rustc` selects
//! the compiler, and `[env]` values are applied to the `rustc -vV` invocation
//! Cargo uses for its own fingerprint. The walk, the accepted file names and
//! the Cargo home resolution live in `input_hash::config`; this module parses
//! what those files contain, and [`merge`] folds the parts the probe needs.
//!
//! The merge rules are Cargo's. A nearer file wins a key an ancestor also
//! sets. A simple `[env]` value does not override a variable the child already
//! receives; `force = true` does. A `relative = true` value is a path resolved
//! against the configuration's anchor, the same anchor as `build.rustc`.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io,
    path::{Path, PathBuf},
};

use super::super::super::input_hash::{effective_cargo_configs_from_with, resolve_cargo_home};
use crate::nested_cargo::NestedCargoEnv;

mod merge;

/// The variable that names Cargo's home directory.
const CARGO_HOME_KEY: &str = "CARGO_HOME";
/// The platform variable that names the home directory Cargo falls back to.
#[cfg(windows)]
const HOME_KEY: &str = "USERPROFILE";
/// See [`HOME_KEY`].
#[cfg(not(windows))]
const HOME_KEY: &str = "HOME";
/// Keys Cargo refuses to set from the `[env]` table.
///
/// Cargo errors on these because its own home and toolchain selection must not
/// be changed from a configuration file. The probe refuses them for the same
/// reason: it could not reproduce the build's environment safely.
const DISALLOWED_ENV_KEYS: [&str; 3] = ["CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"];

/// The configuration facts the probe needs.
pub(super) struct Configuration {
    /// The compiler selected by `build.rustc`, if any file sets it.
    pub(super) compiler: Option<PathBuf>,
    /// The merged `[env]` values, by key.
    pub(super) environment: BTreeMap<String, EnvironmentSetting>,
}

/// One `[env]` entry as Cargo merges it.
pub(super) struct EnvironmentSetting {
    /// The configured value, before relative-path resolution.
    value: OsString,
    /// Whether the value overrides one the child already receives.
    pub(super) force: bool,
    /// Whether `value` is a path relative to the configuration's anchor.
    relative: bool,
    /// The configuration's anchor, used to resolve a relative value.
    anchor: PathBuf,
}

impl EnvironmentSetting {
    /// The value Cargo applies, with a relative value resolved.
    pub(super) fn resolved(&self) -> OsString {
        if self.relative {
            self.anchor.join(&self.value).into_os_string()
        } else {
            self.value.clone()
        }
    }
}

/// Read every effective configuration file and merge what the probe needs.
///
/// # Errors
///
/// Returns the read or parse error, an invalid `build.rustc` or `[env]` shape,
/// a disallowed `[env]` key, an override Cargo cannot read as an `[env]` value,
/// or [`child_cargo_home`]'s error when the environment names no Cargo home.
pub(super) fn configuration(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<Configuration> {
    let cargo_home = child_cargo_home(environment, working_directory)?;
    let configs = effective_cargo_configs_from_with(
        working_directory,
        working_directory,
        cargo_home.as_deref().map(Path::as_os_str),
    )?;
    let mut configuration = merge::merged_configuration(configs)?;
    apply_environment_overrides(&mut configuration.environment, environment)?;
    Ok(configuration)
}

/// Apply Cargo's typed environment overrides to the merged `[env]` table.
///
/// Cargo reads `CARGO_ENV_<KEY>` for every entry the configuration defines and
/// lets it replace the whole entry with a plain string, so `force` and
/// `relative` from the file no longer apply. Cargo converts `true`, `false` and
/// integers to typed values that an `[env]` entry cannot hold, so it fails to
/// read the table; the probe refuses those as well rather than inventing a
/// value Cargo would not use.
///
/// The lookup is exact, even on Windows: Cargo reads typed configuration
/// variables through its case-sensitive snapshot, unlike its direct
/// environment lookups.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when an override holds a boolean or
/// integer that Cargo cannot use as an `[env]` value.
fn apply_environment_overrides(
    entries: &mut BTreeMap<String, EnvironmentSetting>,
    child: &NestedCargoEnv,
) -> io::Result<()> {
    for (key, setting) in entries.iter_mut() {
        let name = override_name(key);
        let Some(value) = child.get(&name) else {
            continue;
        };
        let Some(text) = value.to_str() else {
            continue;
        };
        if is_typed_value(text) {
            return Err(invalid_data(format!(
                "`{name}` is read by Cargo as a boolean or integer, which cannot be an `[env]` \
                 value"
            )));
        }
        *setting = EnvironmentSetting {
            value: OsString::from(text),
            force: false,
            relative: false,
            anchor: PathBuf::new(),
        };
    }
    Ok(())
}

/// Whether Cargo reads an override value as a boolean or integer.
///
/// Cargo's configuration deserializer turns `true`, `false` and integers into
/// typed values before `[env]` is read, and an `[env]` entry can only be a
/// string or a table, so such an override makes the table unreadable.
fn is_typed_value(text: &str) -> bool {
    matches!(text, "true" | "false") || text.parse::<i64>().is_ok()
}

/// The configuration variable Cargo reads as an override of `env.<key>`.
///
/// Cargo uppercases the entry and replaces `-` with `_` to build the variable
/// name, so a key named `rstest-probe` is overridden by
/// `CARGO_ENV_RSTEST_PROBE`.
fn override_name(key: &str) -> String {
    format!("CARGO_ENV_{}", key.replace('-', "_").to_uppercase())
}

/// What one configuration file contributes.
struct ConfigEntry {
    /// The `build.rustc` value, if the file sets one.
    rustc: Option<OsString>,
    /// The `[env]` table as written.
    ///
    /// The entries stay uninterpreted because Cargo merges configuration
    /// tables across files *before* it reads an entry: a nearer file may set
    /// `value` while an ancestor's `force` or `relative` still applies.
    environment: Option<toml::Table>,
}

/// Parse one configuration file's `build.rustc` and `[env]` table.
///
/// The file is parsed as TOML rather than searched as text because Cargo's
/// configuration is TOML: the key may be written as `[build] rustc = "…"`,
/// `build.rustc = "…"`, or inside an inline table, and `[env]` accepts both a
/// string and a table with `value`, `force` and `relative`.
///
/// # Errors
///
/// Returns the read error, the parse error, or [`io::ErrorKind::InvalidData`]
/// when a value has the wrong shape. Each names the file and key.
fn config_entry_in(config: &Path) -> io::Result<ConfigEntry> {
    let text = fs::read_to_string(config).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "cannot read Cargo configuration {}: {error}",
                config.display()
            ),
        )
    })?;
    let document: toml::Value = toml::from_str(&text).map_err(|error| {
        invalid_data(format!(
            "cannot parse Cargo configuration {}: {error}",
            config.display()
        ))
    })?;
    let rustc = match document.get("build").and_then(|build| build.get("rustc")) {
        None => None,
        Some(value) => Some(OsString::from(value.as_str().ok_or_else(|| {
            invalid_data(format!(
                "`build.rustc` in Cargo configuration {} must be a string",
                config.display()
            ))
        })?)),
    };
    let environment = match document.get("env") {
        None => None,
        Some(value) => Some(
            value
                .as_table()
                .ok_or_else(|| {
                    invalid_data(format!(
                        "`[env]` in Cargo configuration {} must be a table",
                        config.display()
                    ))
                })?
                .clone(),
        ),
    };
    Ok(ConfigEntry { rustc, environment })
}

/// Interpret one merged `[env]` entry.
///
/// `source` is the configuration file whose `value` the merge kept, because
/// that file's anchor is what resolves a relative value. The option fields may
/// have come from another file.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when the entry is neither a string
/// nor a table, when `value` is missing or not a string, or when `force` or
/// `relative` is not a boolean.
pub(super) fn environment_setting(
    key: &str,
    value: &toml::Value,
    source: &Path,
) -> io::Result<EnvironmentSetting> {
    let anchor = config_anchor(source).to_path_buf();
    if let Some(simple) = value.as_str() {
        return Ok(EnvironmentSetting {
            value: OsString::from(simple),
            force: false,
            relative: false,
            anchor,
        });
    }
    let table = value.as_table().ok_or_else(|| {
        invalid_data(format!(
            "`env.{key}` in Cargo configuration {} must be a string or table",
            source.display()
        ))
    })?;
    let configured = table
        .get("value")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| {
            invalid_data(format!(
                "`env.{key}.value` in Cargo configuration {} must be a string",
                source.display()
            ))
        })?;
    Ok(EnvironmentSetting {
        value: OsString::from(configured),
        force: optional_bool(table, "force", key, source)?,
        relative: optional_bool(table, "relative", key, source)?,
        anchor,
    })
}

/// Read an optional boolean field from an `[env]` options table.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when the field is present but not a
/// boolean.
fn optional_bool(table: &toml::Table, field: &str, key: &str, source: &Path) -> io::Result<bool> {
    table.get(field).map_or(Ok(false), |value| {
        value.as_bool().ok_or_else(|| {
            invalid_data(format!(
                "`env.{key}.{field}` in Cargo configuration {} must be a boolean",
                source.display()
            ))
        })
    })
}

/// The Cargo home the nested build resolves.
///
/// `CARGO_HOME` is read from the child environment, and a relative value is
/// re-rooted against the directory that build runs in, exactly as Cargo does.
/// When the variable is absent or empty, the default is the child's home
/// directory.
///
/// # Errors
///
/// Returns an error when the child names neither `CARGO_HOME` nor its platform
/// home variable and this process also has no home variable to stand in. The
/// child would then fall back to its account entry, which this process cannot
/// read; guessing from an unrelated home could select a different compiler.
fn child_cargo_home(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<Option<PathBuf>> {
    if let Some(explicit) = environment
        .get_environment_key(CARGO_HOME_KEY)
        .filter(|value| !value.is_empty())
    {
        return Ok(resolve_cargo_home(
            working_directory,
            Some(explicit),
            || None,
        ));
    }
    Ok(child_home(environment)?.map(|home| home.join(".cargo")))
}

/// The home directory the nested build reads.
///
/// The child's own platform variable is authoritative because the filtered
/// environment is what the build sees. On Windows, Cargo treats `USERPROFILE`
/// as set only when it is non-empty and otherwise uses the OS profile folder.
/// This process cannot read the child's OS profile independently of its own
/// `USERPROFILE`, so an absent or empty value refuses rather than consulting
/// an unrelated parent value. On Unix, Cargo falls back to the child's passwd
/// entry, which this process cannot read; when the child omits the variable
/// and this process has one, the two accounts can differ, so the resolution
/// refuses rather than choosing the wrong configuration tree. When this
/// process also has no home variable, [`std::env::home_dir`] resolves the same
/// passwd entry the child would.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] when the child names no usable home
/// and this process cannot establish the same one, naming the variables the
/// environment must supply.
#[cfg(windows)]
fn child_home(environment: &NestedCargoEnv) -> io::Result<Option<PathBuf>> {
    match environment.get_environment_key(HOME_KEY) {
        Some(home) if !home.is_empty() => Ok(Some(PathBuf::from(home))),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "the nested environment sets neither {CARGO_HOME_KEY} nor a non-empty \
                 {HOME_KEY}, so Cargo's configuration home cannot be established for the \
                 child; set one of them for the nested build"
            ),
        )),
    }
}

/// See the Windows variant for the platform rule.
///
/// # Errors
///
/// As the Windows variant.
#[cfg(not(windows))]
fn child_home(environment: &NestedCargoEnv) -> io::Result<Option<PathBuf>> {
    if let Some(home) = environment.get_environment_key(HOME_KEY) {
        return Ok(Some(PathBuf::from(home)));
    }
    if std::env::var_os(HOME_KEY).is_none() {
        return Ok(std::env::home_dir());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "the nested environment sets neither {CARGO_HOME_KEY} nor {HOME_KEY}, so Cargo's \
             configuration home cannot be reproduced; set one of them for the nested build"
        ),
    ))
}

/// The directory a configuration file's relative paths are anchored to.
///
/// Cargo resolves a path in a configuration file relative to the parent of the
/// directory that holds the file, so `.cargo/config.toml` anchors at the
/// project root and `$CARGO_HOME/config.toml` anchors at the Cargo home's
/// parent. Using the file's own directory would read `tools/rustc` from
/// `.cargo/tools/rustc`, and using the command's directory would read it from
/// the fixture; either way the probe could identify a file the build never
/// runs. The empty path is the last resort for a config path with no parent,
/// which a discovered configuration cannot have.
fn config_anchor(config: &Path) -> &Path {
    config
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new(""))
}

/// The error for an `[env]` key Cargo refuses to set.
fn unsupported_key(key: &str) -> io::Error {
    invalid_data(format!(
        "`[env]` setting `{key}` is not supported by Cargo, so the probe cannot reproduce the \
         nested build's environment"
    ))
}

/// Build an invalid-configuration error with one message.
fn invalid_data(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
