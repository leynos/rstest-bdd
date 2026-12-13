//! Cargo's typed environment overrides for the `[env]` table.
//!
//! Cargo reads `CARGO_ENV_<KEY>` for every `[env]` entry the configuration
//! defines and lets it replace the whole entry with a plain string. The probe
//! must apply the same replacement, or it identifies a compiler under a value
//! Cargo never uses. The file merge lives in [`super::merge`]; this module owns
//! only the override step.

use std::{collections::BTreeMap, ffi::OsString, io, path::PathBuf};

use super::{EnvironmentSetting, invalid_data};
use crate::nested_cargo::NestedCargoEnv;

/// Apply Cargo's typed environment overrides to the merged `[env]` table.
///
/// The override replaces the whole entry with a plain string, so `force` and
/// `relative` from the file no longer apply. Cargo converts `true`, `false`
/// and integers to typed values that an `[env]` entry cannot hold, so it fails
/// to read the table; the probe refuses those as well rather than inventing a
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
pub(super) fn apply_environment_overrides(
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
