//! Naming the target specification a configured value points at.
//!
//! Cargo passes the canonicalized path to rustc but compares dependency
//! platforms against the file's stem, so the record keeps both: the path for
//! the cfg probe and the stem for platform matching. A target triple names no
//! file and is left to the caller.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use eyre::{Context, Result};

use super::super::{super::super::fixture_dir, targets::is_specification};

/// The canonical specification file `value` names, if it names one.
///
/// Cargo treats only a `.json` value as a specification and canonicalizes the
/// path before deriving its short name, so a symlink is named after the file
/// it resolves to.
///
/// # Errors
///
/// Returns the canonicalization error for a specification that cannot be
/// resolved.
pub(super) fn specification_path(value: &str) -> Result<Option<PathBuf>> {
    let value = value.trim();
    if !is_specification(value) {
        return Ok(None);
    }
    let path = Path::new(value);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        fixture_dir().join(path)
    };
    let canonical = std::fs::canonicalize(&resolved)
        .wrap_err_with(|| format!("reading target specification {}", resolved.display()))?;
    Ok(Some(canonical))
}

/// The name Cargo compares a specification's platform expressions against.
///
/// Cargo uses the JSON file's stem rather than its `llvm-target`, which may
/// differ from the name the file is known by.
pub(super) fn specification_name(path: &Path) -> Result<String> {
    path.file_stem()
        .and_then(OsStr::to_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            eyre::eyre!(
                "the target specification {} has no UTF-8 file stem",
                path.display()
            )
        })
}
