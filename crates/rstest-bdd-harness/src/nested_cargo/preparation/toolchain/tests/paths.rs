//! Path rules for Cargo's two selector forms.
//!
//! Cargo resolves a direct `RUSTC` differently from a configuration-derived
//! `build.rustc` or `CARGO_BUILD_RUSTC`: the direct variable treats `\` as a
//! separator on every platform, while the configuration value does so only on
//! Windows. These cases pin both rules; the probe's other tests live in the
//! parent module.

use std::path::PathBuf;

use super::{
    super::selection::{resolve_config_compiler_path, resolve_direct_compiler_path},
    nested_directory,
};

#[test]
fn a_backslash_only_value_follows_cargos_selector_rule() {
    // Cargo's `maybe_get_tool` treats `\` as a separator for direct `RUSTC` on
    // every platform, while its `string_to_path` treats it as one only on
    // Windows. A single rule would make the probe join a Unix configuration
    // value Cargo looks up on `PATH`, or search `PATH` for a Windows value
    // Cargo runs from the configuration's directory.
    let value = "tools\\rustc";
    let direct = resolve_direct_compiler_path(value.as_ref(), &nested_directory());
    assert_eq!(
        direct,
        nested_directory().join(value),
        "a direct RUSTC value containing a backslash is always relative"
    );

    let configured = resolve_config_compiler_path(value.as_ref(), &nested_directory());
    if cfg!(windows) {
        assert_eq!(
            configured,
            nested_directory().join(value),
            "a Windows configuration value names a location"
        );
    } else {
        assert_eq!(
            configured,
            PathBuf::from(value),
            "a Unix configuration value with no slash is a bare name for PATH"
        );
    }
}
