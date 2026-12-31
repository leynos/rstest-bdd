//! Windows path-spelling and effective-root boundary regressions.

use std::ffi::OsString;

use rstest::rstest;

use crate::wrappers::{NormalizerInput, normalize_effective_target_root, normalize_target_paths};

#[rstest]
#[case::unc_prefix(
    r"error: feature file not found: \\server\share\cache\target\tests\trybuild\rstest-bdd\x.feature",
    r"\\server\share\cache\target"
)]
#[case::mixed_separators(
    r"error: feature file not found: C:/cache/target\tests\trybuild\rstest-bdd\x.feature",
    r"C:\cache\target"
)]
fn an_effective_target_root_folds_native_windows_paths(#[case] seen: &str, #[case] root: &str) {
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some(root)),
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "native Windows staging paths must fold to the shared token",
    );
}

#[test]
fn an_effective_target_root_folds_native_windows_drive_paths() {
    let seen =
        r"error: feature file not found: C:\cache\target\tests\trybuild\rstest-bdd\x.feature";
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some(r"C:\cache\target")),
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "native Windows staging paths must fold to the shared token",
    );
}

#[rstest]
#[case::sibling_root(
    r"error: feature file not found: C:\cache\target2\tests\trybuild\rstest-bdd\x.feature",
    r"C:\cache\target"
)]
#[case::leading_component(
    r"error: feature file not found: C:\other\cache\target\tests\trybuild\rstest-bdd\x.feature",
    r"C:\cache\target"
)]
#[case::staging_tail_suffix(
    r"error: feature file not found: C:\cache\target\tests\trybuildx\rstest-bdd\x.feature",
    r"C:\cache\target"
)]
fn an_effective_target_root_preserves_windows_boundary_mismatches(
    #[case] seen: &str,
    #[case] root: &str,
) {
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some(root)),
        seen,
        "partial Windows matches across component boundaries must stay unchanged",
    );
}

#[test]
fn the_path_only_normalizer_folds_a_split_workspace_token_in_root() {
    let root = "/$WORKSPACE/cache/target";
    let seen = format!("error: feature file not found: {root}/tests/trybuild/rstest-bdd/x.feature");
    assert_eq!(
        normalize_target_paths(
            NormalizerInput::from(seen.as_str()),
            Some(OsString::from(root)),
            Some(root),
        ),
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "the physical root must fold before target-directory spelling collapse",
    );
}

#[test]
fn the_path_only_normalizer_folds_windows_verbatim_and_mixed_roots() {
    let root = r"\\?\C:\cache\target";
    let seen =
        r"error: feature file not found: C:\cache\target/tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_target_paths(
            NormalizerInput::from(seen),
            Some(OsString::from(r"C:\cache\target")),
            Some(root),
        ),
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "a Windows verbatim effective root must fold when the target spelling uses native separators",
    );
}
