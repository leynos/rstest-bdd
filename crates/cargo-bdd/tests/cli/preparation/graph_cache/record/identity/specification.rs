//! Naming the target specification a configured value points at.
//!
//! Cargo passes the canonicalised path to rustc but compares dependency
//! platforms against the file's stem, so the record keeps both: the path for
//! the cfg probe and the stem for platform matching. A target triple names no
//! file and is left to the caller.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use eyre::Result;

use super::super::super::super::fixture_dir;

/// The specification file `value` names, if it names an existing one.
pub(super) fn specification_path(value: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        fixture_dir().join(path)
    };
    resolved.is_file().then_some(resolved)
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
