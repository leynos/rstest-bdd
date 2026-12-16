//! Reading one merged `[env]` entry the way Cargo's deserializer does.
//!
//! A whole-entry `CARGO_ENV_<key>` override wins before the entry's shape is
//! examined, so an options table with no `value` is replaced rather than
//! refused. Option fields are different: Cargo reads a field's override only
//! for a field the table actually defines, and only under the field's own
//! spelling. A field the table omits keeps its default however the environment
//! spells an override, and a table with no `value` is still an error.
//!
//! The variable names follow Cargo's key forms. The entry keeps its spelling
//! (`CARGO_ENV_probe_mode`), and each option field keeps its lowercase
//! spelling too (`CARGO_ENV_probe_mode_force`), because Cargo reaches both
//! through its case-sensitive map and key forms rather than an upper-cased
//! environment name.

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
/// whole-entry and option-field overrides.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when the entry is neither a string
/// nor a table, when an options table supplies no `value`, when `value` is not
/// a string, when `force` or `relative` is not a boolean, or when an override
/// of a defined field holds a value Cargo cannot read as that field's type.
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
    /// Interpret the options table, letting a defined field's override win.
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

    /// The entry's `value`, from the file or from its override.
    ///
    /// Cargo reads this field as an untyped string, so `3` stays `"3"`. The
    /// override only applies because the table defines `value`; a table
    /// without it is an error, which is what Cargo reports for such a table
    /// when no whole-entry override replaces it.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidData`] when the table supplies no
    /// `value` or the file's `value` is not a string.
    fn value(&self, child: &NestedCargoEnv) -> io::Result<String> {
        let file = self
            .table
            .get("value")
            .and_then(Value::as_str)
            .ok_or_else(|| missing_value(self))?;
        Ok(
            override_text(child, &field_override_name(self.key, "value"))
                .unwrap_or_else(|| file.to_owned()),
        )
    }

    /// A boolean field, defined by the table, with its override outranking.
    ///
    /// A field the table omits stays at its default: Cargo does not read an
    /// override for a field the deserializer never asks for.
    ///
    /// The file's field is parsed first, even when an override exists. Cargo
    /// deserializes the merged table before it compares an override, so a
    /// non-boolean `force` or `relative` fails the build whatever the
    /// environment says; accepting the override would prepare a configuration
    /// the nested build then refuses.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidData`] when the file's field or the
    /// override holds something other than a boolean.
    fn flag(&self, field: &str, child: &NestedCargoEnv) -> io::Result<bool> {
        let Some(configured) = self.table.get(field) else {
            return Ok(false);
        };
        let file = configured.as_bool().ok_or_else(|| {
            invalid_data(format!(
                "`env.{}.{}` in Cargo configuration {} must be a boolean",
                self.key,
                field,
                self.source.display()
            ))
        })?;
        let name = field_override_name(self.key, field);
        override_text(child, &name).map_or(Ok(file), |text| {
            text.parse::<bool>().map_err(|_| {
                invalid_data(format!(
                    "`{name}` must be `true` or `false`, as Cargo reads it"
                ))
            })
        })
    }
}

/// A UTF-8 override value, looked up exactly as Cargo looks it up.
fn override_text(child: &NestedCargoEnv, name: &str) -> Option<String> {
    child
        .get(name)
        .and_then(|value| value.to_str())
        .map(str::to_owned)
}

/// The error for an options table that supplies no `value`.
fn missing_value(options: &Options<'_>) -> io::Error {
    invalid_data(format!(
        "`env.{}.value` in Cargo configuration {} must be a string",
        options.key,
        options.source.display()
    ))
}
