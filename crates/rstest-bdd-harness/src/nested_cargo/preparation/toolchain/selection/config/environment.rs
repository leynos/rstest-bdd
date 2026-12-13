//! Reading one merged `[env]` entry the way Cargo's deserializer does.
//!
//! A whole-entry `CARGO_ENV_<KEY>` override wins before the entry's shape is
//! examined, so an options table with no `value` is replaced rather than
//! refused. Inside an options table each field is read through its own typed
//! configuration key: an environment value outranks the file's field, but a
//! file field of the wrong type is still an error, because Cargo reads both
//! before it chooses.
//!
//! The variable names follow Cargo's key forms: the entry's spelling is kept
//! (`CARGO_ENV_probe_mode`), while each fixed option field is upper-cased
//! (`CARGO_ENV_probe_mode_FORCE`).

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use toml::Value;

use super::{
    EnvironmentSetting,
    config_anchor,
    invalid_data,
    overrides::{field_override_name, whole_entry},
};
use crate::nested_cargo::NestedCargoEnv;

/// Interpret one merged `[env]` entry under Cargo's typed overrides.
///
/// `source` is the nearest configuration file that defines the entry; Cargo
/// resolves a relative value against that file's root. `child` supplies any
/// `CARGO_ENV_<KEY>` and `CARGO_ENV_<KEY>_<FIELD>` overrides.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when the entry is neither a string
/// nor a table, when `value` is missing or not a string, when `force` or
/// `relative` is not a boolean, or when an override holds a value Cargo cannot
/// read as that field's type.
pub(super) fn environment_setting(
    key: &str,
    value: &Value,
    source: &Path,
    child: &NestedCargoEnv,
) -> io::Result<EnvironmentSetting> {
    let anchor = config_anchor(source).to_path_buf();
    if let Some(replacement) = whole_entry(child, key)? {
        return Ok(simple(replacement, anchor));
    }
    match value.as_table() {
        None => Ok(simple(file_string(key, value, source)?, anchor)),
        Some(table) => Options { key, table, source }.setting(anchor, child),
    }
}

/// The string a non-table entry holds, refusing any other shape.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when the entry is neither a string
/// nor a table.
fn file_string(key: &str, value: &Value, source: &Path) -> io::Result<String> {
    value.as_str().map(str::to_owned).ok_or_else(|| {
        invalid_data(format!(
            "`env.{key}` in Cargo configuration {} must be a string or table",
            source.display()
        ))
    })
}

/// A whole-entry setting: a plain value that never forces or anchors.
fn simple(value: String, anchor: PathBuf) -> EnvironmentSetting {
    EnvironmentSetting {
        value: OsString::from(value),
        force: false,
        relative: false,
        anchor,
    }
}

/// The fields of one entry's options table.
struct Options<'a> {
    /// The `[env]` key, used in diagnostics and override names.
    key: &'a str,
    /// The merged options table.
    table: &'a toml::Table,
    /// The nearest configuration file that defines the entry.
    source: &'a Path,
}

impl Options<'_> {
    /// Interpret the options table, letting overrides outrank its fields.
    ///
    /// # Errors
    ///
    /// As [`environment_setting`], for the fields it reads.
    fn setting(&self, anchor: PathBuf, child: &NestedCargoEnv) -> io::Result<EnvironmentSetting> {
        Ok(EnvironmentSetting {
            value: OsString::from(self.value(child)?),
            force: self.flag("force", child)?,
            relative: self.flag("relative", child)?,
            anchor,
        })
    }

    /// The entry's `value`, from the file or an override.
    ///
    /// Cargo reads this field as a typed `String`, so any UTF-8 override is
    /// usable and the file's field is only consulted when none exists.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidData`] when neither source supplies a
    /// string, or when the file's `value` is not a string.
    fn value(&self, child: &NestedCargoEnv) -> io::Result<String> {
        if let Some(text) = child
            .get(&field_override_name(self.key, "value"))
            .and_then(|value| value.to_str())
        {
            return Ok(text.to_owned());
        }
        self.table
            .get("value")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| missing_value(self))
    }

    /// A boolean field, an override outranking the file's value.
    ///
    /// Cargo reads the file's field and the override before it compares them,
    /// so a wrong type on either side is an error even when the other is fine.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidData`] when either source holds
    /// something other than a boolean.
    fn flag(&self, field: &str, child: &NestedCargoEnv) -> io::Result<bool> {
        let file = self
            .table
            .get(field)
            .map(|value| {
                value.as_bool().ok_or_else(|| {
                    invalid_data(format!(
                        "`env.{}.{}` in Cargo configuration {} must be a boolean",
                        self.key,
                        field,
                        self.source.display()
                    ))
                })
            })
            .transpose()?;
        let name = field_override_name(self.key, field);
        let override_value = child
            .get(&name)
            .and_then(|value| value.to_str())
            .map(|text| {
                text.parse::<bool>().map_err(|_| {
                    invalid_data(format!(
                        "`{name}` must be `true` or `false`, as Cargo reads it"
                    ))
                })
            })
            .transpose()?;
        Ok(override_value.or(file).unwrap_or(false))
    }
}

/// The error for an options table that supplies no `value`.
fn missing_value(options: &Options<'_>) -> io::Error {
    invalid_data(format!(
        "`env.{}.value` in Cargo configuration {} must be a string",
        options.key,
        options.source.display()
    ))
}
