//! Target-directory spellings the fixture-path normalizer must fold.

use rstest::rstest;

/// The spellings a target directory reaches the normalizer in.
#[rstest]
#[case::workspace_relative(
    "target/llvm-cov-target",
    "$WORKSPACE/target/llvm-cov-target/tests/trybuild",
    "$WORKSPACE/target/tests/trybuild"
)]
#[case::bare_relative(
    "target/llvm-cov-target",
    "target/llvm-cov-target/tests/trybuild",
    "$WORKSPACE/target/tests/trybuild"
)]
#[case::absolute(
    "/home/runner/work/repo/target",
    "/home/runner/work/repo/target/tests/trybuild",
    "$WORKSPACE/target/tests/trybuild"
)]
#[case::absolute_under_workspace(
    "D:/a/rstest-bdd/rstest-bdd/target/llvm-cov-target",
    "$WORKSPACE/D:/a/rstest-bdd/rstest-bdd/target/llvm-cov-target/tests/trybuild/rstest-bdd/x.feature",
    "$WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature"
)]
fn a_target_directory_folds_to_one_token(
    #[case] target_dir: &str,
    #[case] seen: &str,
    #[case] expected: &str,
) {
    assert_eq!(
        crate::wrappers::normalize_dir_spelling(seen, target_dir),
        expected,
        "the `{target_dir}` spelling must fold to the shared token",
    );
}
