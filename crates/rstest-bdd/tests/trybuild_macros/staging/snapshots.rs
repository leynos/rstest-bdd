//! Target-root-specific snapshot rewriting for trybuild.

use std::{env, io};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs::Dir};

use super::{
    snapshot_io::{read_snapshot_originals, workspace_root_of},
    trybuild_target_directory,
};

pub(super) const TARGET_ROOT_SNAPSHOTS: &[&str] = &[
    "tests/fixtures_macros/scenario_invalid_utf8.stderr",
    "tests/fixtures_macros/scenario_missing_file.stderr",
    "tests/fixtures_macros/scenario_parse_error.stderr",
    "tests/fixtures_macros/scenarios_autodiscovery_invalid_path.stderr",
    "tests/fixtures_macros/scenarios_missing_dir.stderr",
    "tests/fixtures_macros/scenario_unrelatable_path.stderr",
];

/// Restores snapshots whose diagnostics include Cargo's target directory.
///
/// Trybuild compares full diagnostics. When coverage selects a target
/// subdirectory, its otherwise identical feature-path diagnostics need that
/// root for the duration of the comparison. This guard restores checked-in
/// snapshots before the test returns.
pub(crate) struct TargetRootSnapshotGuard {
    crate_root: Utf8PathBuf,
    originals: Vec<(Utf8PathBuf, String)>,
}

impl Drop for TargetRootSnapshotGuard {
    fn drop(&mut self) {
        let Ok(crate_dir) =
            Dir::open_ambient_dir(self.crate_root.as_std_path(), ambient_authority())
        else {
            return;
        };
        for (path, contents) in &self.originals {
            if let Err(error) = crate_dir.write(path.as_std_path(), contents.as_bytes()) {
                tracing::warn!(
                    path = %path,
                    error = %error,
                    "cannot restore trybuild snapshot `{path}`: {error}"
                );
            }
        }
    }
}

/// Render a target root with the platform-independent snapshot separator.
pub(super) fn snapshot_target_root(target_root: &Utf8Path, workspace_root: &Utf8Path) -> String {
    let native_target_root = target_root.as_str();
    let target_root = native_target_root.replace('\\', "/");
    let workspace_root = workspace_root.as_str().replace('\\', "/");
    let target_root_path = Utf8Path::new(&target_root);
    let workspace_root_path = Utf8Path::new(&workspace_root);
    let relative = target_root_path
        .strip_prefix(workspace_root_path)
        .ok()
        .map(Utf8Path::to_owned);

    relative.map_or_else(
        || native_target_root.to_owned(),
        |relative| format!("$WORKSPACE/{relative}"),
    )
}

pub(super) fn apply_snapshot_target_root(original: &str, rendered_target_root: &str) -> String {
    const TRYBUILD_CRATE_ROOT: &str = "$WORKSPACE/target/tests/trybuild/rstest-bdd";

    // The committed snapshots spell the crate root with the shared
    // `$WORKSPACE/target` token. A trybuild-path fixture compares its snapshot
    // verbatim, so each occurrence must become the *full* rendered root —
    // including `llvm-cov-target` on a coverage run — or the comparison sees
    // two different paths. A normalizer-path fixture reads the staged snapshot
    // back and folds the rendered output to the same token, so rebuilding the
    // full root here is consistent with both.
    let separator = std::path::MAIN_SEPARATOR;
    let native_trybuild_root =
        [rendered_target_root, "tests", "trybuild", "rstest-bdd"].join(&separator.to_string());
    let source_with_boundary = format!("{TRYBUILD_CRATE_ROOT}/");
    let replacement_with_boundary = format!("{native_trybuild_root}{separator}");

    original
        .replace(&source_with_boundary, &replacement_with_boundary)
        .replace(TRYBUILD_CRATE_ROOT, &native_trybuild_root)
}

/// Stage temporary target-root-specific snapshots for a trybuild run.
pub(crate) fn stage_target_root_snapshots() -> io::Result<TargetRootSnapshotGuard> {
    let crate_root = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = workspace_root_of(&crate_root)?;
    let target_root = trybuild_target_directory(workspace_root);
    let snapshot_target_root = snapshot_target_root(&target_root, workspace_root);
    let crate_dir = Dir::open_ambient_dir(crate_root.as_std_path(), ambient_authority())?;
    let originals = read_snapshot_originals(&crate_dir)?;

    let guard = TargetRootSnapshotGuard {
        crate_root,
        originals,
    };
    for (path, original) in &guard.originals {
        let adjusted = apply_snapshot_target_root(original, snapshot_target_root.as_str());
        crate_dir.write(path.as_std_path(), adjusted.as_bytes())?;
    }
    Ok(guard)
}
