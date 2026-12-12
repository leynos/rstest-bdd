//! Executable shims for the preparation cases that must run a real program.
//!
//! A shell script is how these cases stand in for a compiler: they need a
//! program that answers `-vV` with a chosen identity and can be replaced in
//! place, which a real toolchain cannot do. The `#[cfg(unix)]` gate lives on
//! the module declaration because creating an executable file needs Unix
//! permissions; the rules the cases pin are not Unix-specific.
//!
//! The helpers live at the preparation level because two test subtrees use
//! them — the toolchain probe's identity cases and the stamp gate's
//! admission case. A private copy in each would be the same rule stated twice.

use std::{fs, io, os::unix::fs::PermissionsExt as _, path::Path};

/// Write an executable shell script at `path`, creating its directory.
pub(crate) fn write_script(path: &Path, body: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("#!/bin/sh\n{body}\n"))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Write a compiler shim whose `-vV` reports `version` in every identity field.
///
/// `version` is test-controlled, so it can be interpolated into the script
/// directly; a value carrying shell syntax is not part of any case.
pub(crate) fn write_compiler(path: &Path, version: &str) -> io::Result<()> {
    write_script(
        path,
        &format!("printf 'release: {version}\\ncommit-hash: {version}\\nhost: host\\n'"),
    )
}

/// Write a compiler shim whose reported release is `RSTEST_BDD_PROBE`.
///
/// The variable comes from Cargo's `[env]` configuration in the admission
/// case, so changing that configuration changes the identity without touching
/// the compiler's path or contents.
pub(crate) fn write_env_compiler(path: &Path) -> io::Result<()> {
    write_script(
        path,
        "printf 'release: %s\\ncommit-hash: env\\nhost: host\\n' \"$RSTEST_BDD_PROBE\"",
    )
}
