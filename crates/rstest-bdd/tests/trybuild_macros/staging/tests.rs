//! Target-directory and snapshot-rendering regression tests for trybuild support.

use rstest::rstest;

use super::*;

#[rstest]
#[case::default_target(
    "/workspace/target/debug/deps/trybuild_macros-a1b2c3",
    "/workspace/target"
)]
#[case::coverage_target(
    "/workspace/target/llvm-cov-target/debug/deps/trybuild_macros-a1b2c3",
    "/workspace/target/llvm-cov-target"
)]
#[case::build_directory_layout(
    "/workspace/target/debug/build/rstest-bdd/d195883d3c395ab2/out/\
     trybuild_macros-d195883d3c395ab2",
    "/workspace/target"
)]
#[case::build_directory_layout_coverage_target(
    "/workspace/target/llvm-cov-target/debug/build/rstest-bdd/d195883d3c395ab2/out/\
     trybuild_macros-d195883d3c395ab2",
    "/workspace/target/llvm-cov-target"
)]
fn derives_target_root_from_test_executable(#[case] executable: &str, #[case] expected: &str) {
    assert_eq!(
        target_directory_from_test_executable(Utf8Path::new(executable)),
        Some(Utf8PathBuf::from(expected)),
        "{executable} should resolve to the target root {expected}"
    );
}

#[rstest]
#[case::unrecognized_directory("/workspace/target/debug/examples/trybuild_macros-a1b2c3")]
#[case::out_without_build_directory(
    "/workspace/target/debug/other/rstest-bdd/d195883d3c395ab2/out/\
     trybuild_macros-d195883d3c395ab2"
)]
#[case::out_too_close_to_the_root("/out/trybuild_macros-d195883d3c395ab2")]
#[case::bare_executable_name("trybuild_macros-a1b2c3")]
fn rejects_executables_outside_cargos_layouts(#[case] executable: &str) {
    assert_eq!(
        target_directory_from_test_executable(Utf8Path::new(executable)),
        None,
        "{executable} is not under a recognized Cargo layout"
    );
}

#[test]
#[serial_test::serial(trybuild_target_directory)]
fn target_directory_uses_running_test_executable() {
    let workspace_root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Utf8Path::parent)
        .expect("workspace root must be two levels above the manifest directory");
    let expected = target_directory_from_running_test_executable().expect(
        "integration tests should run from Cargo's `deps` or `build/<package>/<hash>/out` \
         directory",
    );

    assert_eq!(trybuild_target_directory(workspace_root), expected);
}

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

#[rstest]
#[case::feature_suffix(
    "$WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x.feature",
    "tests/features/x.feature"
)]
#[case::trybuild_crate_root("$WORKSPACE/target/tests/trybuild/rstest-bdd", "")]
fn outside_snapshot_root_uses_native_trybuild_prefix(#[case] original: &str, #[case] suffix: &str) {
    let target_root = r"C:\outside\target";
    let separator = std::path::MAIN_SEPARATOR;
    let mut expected =
        [target_root, "tests", "trybuild", "rstest-bdd"].join(&separator.to_string());
    if !suffix.is_empty() {
        expected.push(separator);
        expected.push_str(suffix);
    }

    assert_eq!(apply_snapshot_target_root(original, target_root), expected);
}
