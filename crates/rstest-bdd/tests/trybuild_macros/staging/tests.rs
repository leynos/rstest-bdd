//! Snapshot-rendering regression tests for trybuild support.

use std::{env, io};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs::Dir};
use rstest::rstest;

use super::{
    filesystem::collect_feature_files,
    snapshots::{TARGET_ROOT_SNAPSHOTS, apply_snapshot_target_root, snapshot_target_root},
};

#[rstest]
#[case::workspace_target("/workspace/target", "/workspace", "$WORKSPACE/target")]
#[case::coverage_target(
    "/workspace/target/llvm-cov-target",
    "/workspace",
    "$WORKSPACE/target/llvm-cov-target"
)]
#[case::windows_separators(
    r"C:\workspace\target\llvm-cov-target",
    r"C:\workspace",
    "$WORKSPACE/target/llvm-cov-target"
)]
#[case::outside_workspace("/shared/target", "/workspace", "/shared/target")]
#[case::outside_workspace_with_windows_separators(
    r"C:\outside\target",
    r"D:\workspace",
    r"C:\outside\target"
)]
fn renders_snapshot_target_root(
    #[case] target_root: &str,
    #[case] workspace_root: &str,
    #[case] expected: &str,
) {
    assert_eq!(
        snapshot_target_root(Utf8Path::new(target_root), Utf8Path::new(workspace_root)),
        expected
    );
}

/// A token substitution preserves the snapshot's forward slashes, whatever
/// the rendered root's own separators, so the tail keeps the crate-relative
/// form trybuild compares against.
#[rstest]
#[case::feature_suffix(
    "$WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x.feature",
    r"C:\outside\target/tests/trybuild/rstest-bdd/tests/features/x.feature"
)]
#[case::trybuild_crate_root(
    "$WORKSPACE/target/tests/trybuild/rstest-bdd",
    r"C:\outside\target/tests/trybuild/rstest-bdd"
)]
fn token_substitution_keeps_the_snapshot_separators(
    #[case] original: &str,
    #[case] expected: &str,
) {
    assert_eq!(
        apply_snapshot_target_root(original, r"C:\outside\target"),
        expected,
        "`{original}` should be rewritten to `{expected}`"
    );
}

/// A coverage run renders `llvm-cov-target` inside the target root, and the
/// staged snapshot must carry that full root to match a trybuild-path fixture.
#[rstest]
#[case::feature_suffix(
    "$WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x.feature",
    "tests/features/x.feature"
)]
#[case::trybuild_crate_root("$WORKSPACE/target/tests/trybuild/rstest-bdd", "")]
fn coverage_root_is_written_in_full(#[case] original: &str, #[case] suffix: &str) {
    let target_root = "$WORKSPACE/target/llvm-cov-target";
    let mut expected = format!("{target_root}/tests/trybuild/rstest-bdd");
    if !suffix.is_empty() {
        expected.push('/');
        expected.push_str(suffix);
    }

    assert_eq!(
        apply_snapshot_target_root(original, target_root),
        expected,
        "`{original}` should carry the full coverage root `{expected}`"
    );
}

#[test]
#[serial_test::serial(trybuild_target_directory)]
fn every_snapshot_naming_the_target_root_is_rewritten() -> io::Result<()> {
    let crate_root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = Dir::open_ambient_dir(crate_root, ambient_authority())?;
    let mut snapshots = Vec::new();
    collect_stderr_files(&dir, Utf8Path::new("tests"), &mut snapshots)?;

    let mut missing = Vec::new();
    for snapshot in snapshots {
        let contents = dir.read_to_string(snapshot.as_std_path())?;
        // The list uses forward slashes; native joins use the platform
        // separator, so compare in the list's spelling.
        let listed = snapshot.as_str().replace('\\', "/");
        if contents.contains("$WORKSPACE/target")
            && !TARGET_ROOT_SNAPSHOTS.contains(&listed.as_str())
        {
            missing.push(snapshot.into_string());
        }
    }

    assert!(
        missing.is_empty(),
        concat!(
            "snapshots naming $WORKSPACE/target need a TARGET_ROOT_SNAPSHOTS entry, ",
            "otherwise coverage runs compare against the wrong root: {missing:?}"
        ),
        missing = missing
    );
    Ok(())
}

fn collect_stderr_files(
    dir: &Dir,
    current: &Utf8Path,
    snapshots: &mut Vec<Utf8PathBuf>,
) -> io::Result<()> {
    for entry in dir.read_dir(current.as_std_path())? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        let relative = current.join(file_name);
        if entry.file_type()?.is_dir() {
            collect_stderr_files(dir, relative.as_path(), snapshots)?;
        } else if file_name.ends_with(".stderr") {
            snapshots.push(relative);
        }
    }
    Ok(())
}

/// Staging walks nested directories, reads only `.feature` files, and folds
/// CRLF bytes to LF so a Windows checkout stages the same feature bytes as the
/// committed LF fixture.
#[test]
fn collect_feature_files_folds_crlf_and_skips_other_files() -> io::Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let dir = Dir::open_ambient_dir(temp_dir.path(), ambient_authority())?;
    let nested = Utf8Path::new("nested");
    dir.create_dir(nested.as_std_path())?;
    dir.write("nested/feature.feature", b"Feature: CRLF\r\n")?;
    dir.write("notes.txt", b"not a feature\r\n")?;

    let mut features = Vec::new();
    collect_feature_files(&dir, Utf8Path::new("."), &mut features)?;
    features.sort_by(|a, b| a.0.cmp(&b.0));

    let expected_relative = nested.join("feature.feature").into_string();
    assert_eq!(
        features,
        vec![(expected_relative, String::from("Feature: CRLF\n"))],
        "only nested `.feature` files should be collected with LF endings"
    );
    Ok(())
}
