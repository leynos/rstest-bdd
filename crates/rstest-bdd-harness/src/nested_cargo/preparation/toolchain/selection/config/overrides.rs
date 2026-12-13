//! Cargo's typed environment overrides for the `[env]` table.
//!
//! Cargo reads a typed `CARGO_ENV_<KEY>` variable for every `[env]` entry and
//! for every field of an option table, and the variable's definition outranks
//! the file's. A whole-entry override replaces whatever shape the file used,
//! including an options table missing its required `value`, and a field
//! override supplies `value`, `force` or `relative` individually.
//!
//! Names keep the entry's spelling. Cargo builds an `[env]` entry's variable
//! name through its case-sensitive key form, so `probe_mode` is overridden by
//! `CARGO_ENV_probe_mode`, not `CARGO_ENV_PROBE_MODE`, and an option field by
//! `CARGO_ENV_probe_mode_force`, not `..._FORCE`; upper-casing either would
//! read a variable Cargo ignores.
//!
//! The file merge lives in [`super::merge`] and the entry interpretation in
//! [`super::environment`]; this module owns only the override names and the
//! whole-entry lookup.

use std::io;

use super::invalid_data;
use crate::nested_cargo::NestedCargoEnv;

/// The whole-entry override Cargo reads for `key`, if the child sets one.
///
/// The variable's name keeps the map key's spelling, and the lookup is exact:
/// Cargo reads typed configuration variables through its case-sensitive
/// snapshot. A non-UTF-8 value is invisible to that snapshot, so it is ignored
/// and the file's entry stands.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidData`] when the override holds a boolean or
/// integer that Cargo cannot use as an `[env]` value.
pub(super) fn whole_entry(child: &NestedCargoEnv, key: &str) -> io::Result<Option<String>> {
    let name = format!("CARGO_ENV_{key}");
    let Some(text) = child.get(&name).and_then(|value| value.to_str()) else {
        return Ok(None);
    };
    if is_typed_value(text) {
        return Err(typed_override(&name));
    }
    Ok(Some(text.to_owned()))
}

/// Whether Cargo reads an override value as a boolean or integer.
///
/// Cargo's configuration deserializer turns `true`, `false` and integers into
/// typed values before `[env]` is read, and an `[env]` entry can only be a
/// string or a table, so such an override makes the table unreadable.
fn is_typed_value(text: &str) -> bool {
    matches!(text, "true" | "false") || text.parse::<i64>().is_ok()
}

/// The error for an override Cargo cannot use as an `[env]` value.
pub(super) fn typed_override(name: &str) -> io::Error {
    invalid_data(format!(
        "`{name}` is read by Cargo as a boolean or integer, which cannot be an `[env]` value"
    ))
}

/// The configuration variable Cargo reads as an override of an option field.
///
/// Cargo reaches the field through its case-sensitive table entry, so the
/// field keeps its spelling: `CARGO_ENV_probe_mode_force`, never
/// `..._FORCE`. An upper-cased spelling is a variable Cargo ignores.
pub(super) fn field_override_name(key: &str, field: &str) -> String {
    format!("CARGO_ENV_{key}_{field}")
}
