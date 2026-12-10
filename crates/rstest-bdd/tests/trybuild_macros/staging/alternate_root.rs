//! Windows alternate-root fixture for the unrelatable-path compile-fail test.

#![cfg(windows)]

use std::{env, io, path::Path as StdPath};

use camino::Utf8Path;

use super::trybuild_target_directory;

/// The fixed `C:` path the feature is staged on.
const UNRELATABLE_FEATURE_PATH: &str = r"C:\Users\Public\rstest-bdd-unrelatable\x.feature";

/// A staged feature file on Windows' `C:` root.
///
/// Keeping the file alive through the compile-fail invocation ensures the macro
/// can load it before it checks the intentionally different filesystem root.
/// Dropping the guard removes this exact staged file and its empty directory.
pub(crate) struct AlternateFeatureRoot;

impl Drop for AlternateFeatureRoot {
    fn drop(&mut self) {
        let path = StdPath::new(UNRELATABLE_FEATURE_PATH);
        let _ = std::fs::remove_file(path);
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
}

/// Stage the unrelatable-path feature fixture on Windows' alternate root.
///
/// `#[scenario]` loads its feature before emitting its tracking item. Copying
/// the staged fixture to `C:` gives that load a real feature while the
/// trybuild crate remains on the hosted runner's `D:` workspace root.
pub(crate) fn stage_unrelatable_feature_root() -> io::Result<Option<AlternateFeatureRoot>> {
    let crate_root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = crate_root
        .parent()
        .and_then(Utf8Path::parent)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "workspace root must exist"))?;
    let target_root = trybuild_target_directory(workspace_root);
    if target_root.as_std_path().starts_with(r"C:\") {
        // Lading's publish preflight uses a temporary C: target. The fixed C:
        // fixture cannot exercise an unrelatable root there; the ordinary
        // Windows CI target is on D: and retains the compile-fail coverage.
        return Ok(None);
    }

    let source = crate_root.join("tests/fixtures_macros/unrelatable/x.feature");
    let destination = StdPath::new(UNRELATABLE_FEATURE_PATH);
    let Some(parent) = destination.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "alternate feature path must have a parent directory",
        ));
    };
    std::fs::create_dir_all(parent)?;
    std::fs::copy(&source, destination)?;
    Ok(Some(AlternateFeatureRoot))
}
