//! Target-directory spellings the fixture-path normalizer must fold.

use std::ffi::OsString;

use rstest::rstest;

use crate::{
    normalize_fixture_paths,
    wrappers::{
        NormalizerInput,
        normalize_dir_spelling,
        normalize_effective_target_root,
        normalize_target_dir,
        normalize_target_paths,
    },
};

/// The workspace root the normalizer derives spellings from.
fn workspace_root() -> String {
    let manifest = camino::Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(camino::Utf8Path::parent)
        .map_or_else(|| manifest.to_string(), camino::Utf8Path::to_string)
}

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
#[case::single_component_workspace_relative(
    "build",
    "$WORKSPACE/build/tests/trybuild",
    "$WORKSPACE/target/tests/trybuild"
)]
#[case::single_component_bare_relative(
    "build",
    "build/tests/trybuild",
    "$WORKSPACE/target/tests/trybuild"
)]
#[case::target_spelling_prefixes_tests(
    "target/t",
    "$WORKSPACE/target/t/tests/trybuild/x.feature",
    "$WORKSPACE/target/tests/trybuild/x.feature"
)]
#[case::target_spelling_does_not_match_tests_component(
    "target/t",
    "$WORKSPACE/target/tests/trybuild/x.feature",
    "$WORKSPACE/target/tests/trybuild/x.feature"
)]
#[case::bare_target_spelling_prefixes_tests(
    "target/t",
    "target/t/tests/trybuild/x.feature",
    "$WORKSPACE/target/tests/trybuild/x.feature"
)]
#[case::target_spelling_overlaps_staging_path(
    "target/tests",
    "$WORKSPACE/target/tests/tests/trybuild/x.feature",
    "$WORKSPACE/target/tests/trybuild/x.feature"
)]
fn a_target_directory_folds_to_one_token(
    #[case] target_dir: &str,
    #[case] seen: &str,
    #[case] expected: &str,
) {
    assert_eq!(
        normalize_dir_spelling(NormalizerInput::from(seen), target_dir),
        expected,
        "the `{target_dir}` spelling must fold to the shared token",
    );
}

/// A CI value, absolute under the workspace root with Windows separators,
/// renders relative to `$WORKSPACE` with forward slashes.
#[test]
fn an_absolute_root_directory_folds_to_one_token() {
    let suffix = "target/llvm-cov-target";
    let target_dir = format!("{}/{suffix}", workspace_root().replace('/', "\\"));
    for seen in [
        format!("$WORKSPACE/{suffix}/tests/trybuild"),
        format!(
            "{}/{suffix}/tests/trybuild",
            workspace_root().replace('\\', "/")
        ),
        format!(
            "{}/{suffix}/tests/trybuild",
            workspace_root().replace('/', "\\")
        ),
    ] {
        assert_eq!(
            normalize_dir_spelling(NormalizerInput::from(seen.as_str()), &target_dir),
            "$WORKSPACE/target/tests/trybuild",
            "the rendered `{seen}` must fold to the shared token",
        );
    }
}

/// Normalized text is unchanged by a second pass.
#[rstest::rstest]
#[case(
    "target/llvm-cov-target",
    "$WORKSPACE/target/llvm-cov-target/tests/trybuild",
    "$WORKSPACE/target/tests/trybuild"
)]
#[case(
    "target/tests",
    "$WORKSPACE/target/tests/tests/trybuild/x.feature",
    "$WORKSPACE/target/tests/trybuild/x.feature"
)]
fn folding_is_idempotent(#[case] target_dir: &str, #[case] seen: &str, #[case] expected: &str) {
    let once = normalize_dir_spelling(NormalizerInput::from(seen), target_dir);
    assert_eq!(
        once, expected,
        "the first pass must fold `{seen}` for `{target_dir}`",
    );
    assert_eq!(
        normalize_dir_spelling(NormalizerInput::from(once.as_str()), target_dir),
        expected,
        "a second pass must not change normalized text for `{target_dir}`",
    );
}

/// The exact CI rendering: trybuild's staging tree under `$WORKSPACE`.
#[test]
fn the_ci_rendering_folds_to_one_token() {
    let seen = concat!(
        "$WORKSPACE/target/llvm-cov-target/tests/trybuild/rstest-bdd/",
        "unclosed_docstring.feature"
    );
    assert_eq!(
        normalize_dir_spelling(
            NormalizerInput::from(seen),
            "D:/a/rstest-bdd/rstest-bdd/target/llvm-cov-target",
        ),
        "$WORKSPACE/target/tests/trybuild/rstest-bdd/unclosed_docstring.feature",
        "the CI rendering must fold to the shared token",
    );
}

/// A `$WORKSPACE` path with no target directory keeps its spelling.
#[test]
fn an_ordinary_workspace_path_is_unchanged() {
    let seen = "$WORKSPACE/docs/users-guide.md";
    assert_eq!(
        normalize_dir_spelling(NormalizerInput::from(seen), "target/llvm-cov-target"),
        seen,
        "an ordinary workspace path must not be rewritten",
    );
}

/// A bare `target` spelling (`CARGO_TARGET_DIR=./target`) never doubles the
/// `$WORKSPACE` prefix it sits inside.
///
/// The spelling `target` occurs inside the shared `$WORKSPACE/target` token,
/// so a naive replacement would yield `$WORKSPACE/$WORKSPACE/target/...`. The
/// sentinel substitution collapses every occurrence to exactly one token.
#[rstest::rstest]
#[case("./target")]
#[case("target")]
fn a_bare_target_spelling_does_not_double_the_prefix(#[case] target_dir: &str) {
    let seen = "$WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_dir_spelling(NormalizerInput::from(seen), target_dir),
        seen,
        "the `{target_dir}` spelling must leave the token uncorrupted",
    );
}

#[test]
fn an_absent_target_directory_leaves_input_unchanged() {
    let seen = "$WORKSPACE/build/tests/trybuild";
    assert_eq!(
        normalize_target_dir(NormalizerInput::from(seen), None),
        seen,
        "an unset target directory must leave the input unchanged"
    );
}

#[test]
fn a_configured_target_directory_is_folded_at_the_boundary() {
    let seen = "$WORKSPACE/build/tests/trybuild";
    assert_eq!(
        normalize_target_dir(NormalizerInput::from(seen), Some(OsString::from("build"))),
        "$WORKSPACE/target/tests/trybuild",
        "a configured target directory must fold through the boundary"
    );
}

#[cfg(unix)]
fn non_unicode_target_dir() -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(vec![b'/', 0xff])
}

#[cfg(windows)]
fn non_unicode_target_dir() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&[0xd800])
}

#[cfg(any(unix, windows))]
#[test]
fn a_non_unicode_target_directory_is_ignored_at_the_boundary() {
    let seen = "$WORKSPACE/build/tests/trybuild";
    assert_eq!(
        normalize_target_dir(NormalizerInput::from(seen), Some(non_unicode_target_dir())),
        seen,
        "a non-Unicode target directory must leave the input unchanged"
    );
}

#[test]
fn the_fixture_path_normalizer_uses_the_injected_target_directory() {
    let seen = "error: failed to load $WORKSPACE/build/tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_fixture_paths(NormalizerInput::from(seen), Some(OsString::from("build"))),
        "error: failed to load $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "the complete normalizer must fold the injected target directory"
    );
}

#[test]
fn the_fixture_path_normalizer_leaves_paths_alone_without_a_target_directory() {
    let seen = "error: failed to load $WORKSPACE/build/tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_fixture_paths(NormalizerInput::from(seen), None),
        seen,
        "an unset injected target directory must leave the input unchanged"
    );
}

#[cfg(any(unix, windows))]
#[test]
fn the_fixture_path_normalizer_ignores_a_non_unicode_target_directory() {
    let seen = "error: failed to load $WORKSPACE/build/tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_fixture_paths(NormalizerInput::from(seen), Some(non_unicode_target_dir())),
        seen,
        "a non-Unicode injected target directory must leave the input unchanged"
    );
}

#[rstest]
#[case::missing_file(
    "error: feature file not found: /cache/target/tests/trybuild/rstest-bdd/tests/features/x.feature",
    "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x.feature"
)]
#[case::missing_directory(
    "error: failed to read directory `/cache/target/tests/trybuild/rstest-bdd/tests/features/x`: directory not found",
    "error: failed to read directory `$WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x`: directory not found"
)]
#[case::parse_error(
    "error: failed to parse feature file /cache/target/tests/trybuild/rstest-bdd/x.feature: invalid",
    "error: failed to parse feature file $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature: invalid"
)]
#[case::windows_backslash_effective_root(
    r"/cache/target\tests\trybuild\rstest-bdd\x.feature",
    r"$WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature"
)]
fn an_effective_target_root_folds_only_staging_paths(#[case] seen: &str, #[case] expected: &str) {
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some("/cache/target")),
        expected,
        "the physical effective root must fold to the shared token",
    );
}

#[rstest]
#[case::relative_path("tests/features/x.feature")]
#[case::unrelated_absolute_path("/cache/target/other/x.feature")]
#[case::already_normalized("$WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x.feature")]
fn an_effective_target_root_leaves_other_paths_unchanged(#[case] seen: &str) {
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some("/cache/target")),
        seen,
        "paths outside the effective staging tree must be unchanged",
    );
}

#[test]
fn effective_target_root_folding_is_idempotent() {
    let once = normalize_effective_target_root(
        NormalizerInput::from("/cache/target/tests/trybuild/rstest-bdd/x.feature"),
        Some("/cache/target"),
    );
    assert_eq!(
        normalize_effective_target_root(
            NormalizerInput::from(once.as_str()),
            Some("/cache/target")
        ),
        once,
        "a second pass must not change normalized output",
    );
}

#[test]
fn the_path_only_normalizer_uses_the_injected_effective_root() {
    let seen = "error: feature file not found: /cache/target/tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_target_paths(
            NormalizerInput::from(seen),
            Some(OsString::from("/work/repo/target")),
            Some("/cache/target"),
        ),
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "the path-only normalizer must fold the effective root without altering diagnostic text",
    );
}

#[test]
fn the_path_only_normalizer_preserves_relative_and_normalized_paths() {
    for seen in [
        "tests/fixtures_macros/scenario_missing_file.rs",
        "$WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
    ] {
        assert_eq!(
            normalize_target_paths(
                NormalizerInput::from(seen),
                Some(OsString::from("/work/repo/target")),
                Some("/cache/target"),
            ),
            seen,
            "`{seen}` must be preserved by the path-only normalizer",
        );
    }
}

#[test]
fn an_effective_target_root_folds_a_nested_workspace_target_staging_path() {
    let seen = "$WORKSPACE/.cache/target/tests/trybuild/rstest-bdd/tests/features/x.feature";
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some("/cache/target")),
        seen,
        "a spelling nested in an already-normalized workspace path must not match again",
    );
}

#[test]
fn the_path_only_normalizer_folds_an_ordinary_external_target_root() {
    let seen = concat!(
        "error: feature file not found: ",
        "/tmp/external-target/tests/trybuild/rstest-bdd/tests/features/x.feature",
    );
    assert_eq!(
        normalize_target_paths(
            NormalizerInput::from(seen),
            Some(OsString::from("/tmp/external-target")),
            Some("/tmp/external-target"),
        ),
        concat!(
            "error: feature file not found: ",
            "$WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x.feature",
        ),
        "an ordinary external target root must fold without changing diagnostic text",
    );
}

#[test]
fn a_wrapper_redirected_missing_file_diagnostic_matches_the_snapshot() {
    const EXPECTED: &str = include_str!("../../fixtures_macros/scenario_missing_file.stderr");
    let seen = concat!(
        "error: feature file not found: ",
        "/home/runner/.cache/mbx/targets/v1/abc/tests/trybuild/rstest-bdd/",
        "tests/features/does_not_exist.feature\n",
        " --> tests/fixtures_macros/scenario_missing_file.rs:6:1\n",
        "  |\n",
        "6 | #[scenario(path = \"tests/features/does_not_exist.feature\")]\n",
        "  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n",
        "  |\n",
        "  = note: this error originates in the attribute macro `scenario` ",
        "(in Nightly builds, run with -Z macro-backtrace for more info)\n",
    );
    assert_eq!(
        normalize_target_paths(
            NormalizerInput::from(seen),
            Some(OsString::from("/work/rstest-bdd/target")),
            Some("/home/runner/.cache/mbx/targets/v1/abc"),
        ),
        EXPECTED,
        "a wrapper's physical target root must fold to the snapshot's stable path",
    );
}
