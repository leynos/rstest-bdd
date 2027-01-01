//! Fixture paths and feature staging for trybuild.

use std::{env, io};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs::Dir};
use rstest_bdd_patterns::source::MAX_FEATURE_RAW_BYTES;

use super::{
    filesystem::{collect_feature_files, remove_dir_if_exists, write_feature_files},
    trybuild_target_directory,
};

const MACROS_FIXTURES_DIR: &str = "tests/fixtures_macros";
const FEATURES_DIR: &str = "tests/features";
const FEATURES_AUTO_DIR: &str = "tests/features/auto";
/// Raw bytes for a feature the loader must reject as non-UTF-8.
///
/// The source file cannot carry a `.feature` extension because staging reads
/// every staged feature as text; it is renamed when copied.
const INVALID_UTF8_SOURCE: &str = "invalid_utf8.feature.bin";
const INVALID_UTF8_STAGED: &str = "invalid_utf8.feature";
/// Staged feature one byte over the inclusive raw cap.
///
/// Generated during staging so the binary-sized fixture is not committed.
const OVERSIZED_FEATURE_STAGED: &str = "oversized.feature";

/// Returns the path to a macro fixture file, staging support files first.
///
/// Ensures that feature files are staged to the trybuild test environment
/// before returning the fixture path, so that macros can locate their
/// dependencies at compile time.
///
/// # Parameters
///
/// * `case` - The fixture file name (e.g., `"step_macros.rs"`).
///
/// # Returns
///
/// The full path to the fixture file as a [`Utf8PathBuf`].
pub(crate) fn macros_fixture(case: &str) -> Utf8PathBuf {
    ensure_trybuild_support_files();
    Utf8PathBuf::from(MACROS_FIXTURES_DIR).join(case)
}

/// Returns the path to a UI fixture file.
///
/// UI fixtures do not require feature file staging since they test
/// attribute macro diagnostics rather than scenario parsing.
///
/// # Parameters
///
/// * `case` - The fixture file name (e.g., `"datatable_wrong_type.rs"`).
///
/// # Returns
///
/// The full path to the fixture file as a [`Utf8PathBuf`].
pub(crate) fn ui_fixture(case: &str) -> Utf8PathBuf {
    Utf8PathBuf::from("tests/ui_macros").join(case)
}

#[expect(clippy::expect_used, reason = "test setup failure should panic")]
fn ensure_trybuild_support_files() {
    use std::sync::OnceLock;
    static TRYBUILD_SUPPORT: OnceLock<()> = OnceLock::new();
    TRYBUILD_SUPPORT.get_or_init(|| {
        stage_trybuild_support_files().expect("failed to stage trybuild support files");
    });
}

fn stage_trybuild_support_files() -> io::Result<()> {
    let crate_root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    // This crate lives two levels down from the workspace root (workspace/crates/rstest-bdd),
    // so parent().and_then(parent) targets the workspace root. Update if the layout changes.
    let workspace_root = crate_root
        .parent()
        .and_then(Utf8Path::parent)
        .map(Utf8Path::to_owned)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "workspace root must exist"))?;
    let target_dir = trybuild_target_directory(&workspace_root);
    let target_dir_handle = Dir::open_ambient_dir(target_dir.as_std_path(), ambient_authority())?;

    let trybuild_crate_relative = Utf8Path::new("tests/trybuild/rstest-bdd");
    let workspace_features_relative = Utf8Path::new("tests/trybuild/features");

    remove_dir_if_exists(&target_dir_handle, workspace_features_relative)?;
    remove_dir_if_exists(&target_dir_handle, trybuild_crate_relative)?;

    target_dir_handle.create_dir_all(workspace_features_relative.as_std_path())?;
    target_dir_handle.create_dir_all(trybuild_crate_relative.as_std_path())?;

    let crate_dir = Dir::open_ambient_dir(crate_root.as_std_path(), ambient_authority())?;
    let features_dir = crate_dir.open_dir(FEATURES_DIR)?;
    let mut features = Vec::new();
    collect_feature_files(&features_dir, Utf8Path::new("."), &mut features)?;
    features.sort_by(|a, b| a.0.cmp(&b.0));

    let fixtures_dir = crate_dir.open_dir(MACROS_FIXTURES_DIR)?;
    let mut fixture_features = Vec::new();
    collect_feature_files(&fixtures_dir, Utf8Path::new("."), &mut fixture_features)?;
    fixture_features.sort_by(|a, b| a.0.cmp(&b.0));

    write_feature_files(
        &target_dir_handle,
        workspace_features_relative.as_std_path(),
        &features,
    )?;
    write_feature_files(
        &target_dir_handle,
        trybuild_crate_relative.as_std_path(),
        &fixture_features,
    )?;

    // Stage the non-UTF-8 feature beside the fixture that references it.
    target_dir_handle.write(
        trybuild_crate_relative.join(INVALID_UTF8_STAGED),
        fixtures_dir.read(INVALID_UTF8_SOURCE)?,
    )?;

    // Stage a feature one byte over the raw cap so the compile-fail fixture
    // exercises the production size rejection without a committed large file.
    let oversized = vec![b'a'; MAX_FEATURE_RAW_BYTES + 1];
    target_dir_handle.write(
        trybuild_crate_relative.join(OVERSIZED_FEATURE_STAGED),
        oversized,
    )?;

    // Stage auto-discovery feature files for `scenarios!` compile-pass test.
    // Derive auto features as a subset of the main features list to avoid
    // re-walking the filesystem. Strip the "auto" prefix since the destination
    // directory already includes the "auto" segment. Use Utf8Path::strip_prefix
    // for cross-platform path separator handling.
    let auto_features: Vec<_> = features
        .into_iter()
        .filter_map(|(path, contents)| {
            Utf8Path::new(&path)
                .strip_prefix("auto")
                .ok()
                .map(|stripped| (stripped.to_string(), contents))
        })
        .collect();

    if !auto_features.is_empty() {
        let auto_dest = trybuild_crate_relative.join(FEATURES_AUTO_DIR);
        target_dir_handle.create_dir_all(auto_dest.as_std_path())?;
        write_feature_files(&target_dir_handle, auto_dest.as_std_path(), &auto_features)?;
    }

    Ok(())
}
