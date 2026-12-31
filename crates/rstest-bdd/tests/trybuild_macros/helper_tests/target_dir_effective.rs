//! Effective target-root normalization regression tests.

use std::ffi::OsString;

use rstest::rstest;

use crate::wrappers::{NormalizerInput, normalize_effective_target_root, normalize_target_paths};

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
#[case::sibling_root_prefix("/cache/target2/tests/trybuild/rstest-bdd/x.feature")]
#[case::leading_component_match("/other/cache/target/tests/trybuild/rstest-bdd/x.feature")]
#[case::staging_tail_suffix("/cache/target/tests/trybuildx/x.feature")]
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
fn an_effective_target_root_leaves_a_nested_workspace_target_staging_path_unchanged() {
    let seen = "$WORKSPACE/.cache/target/tests/trybuild/rstest-bdd/tests/features/x.feature";
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some("/cache/target")),
        seen,
        "a spelling nested in an already-normalized workspace path must not match again",
    );
}

#[test]
fn an_effective_target_root_preserves_trailing_space_in_non_blank_roots() {
    let seen = "error: feature file not found: /cache/target /tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some("/cache/target ")),
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "a non-blank physical root must retain its trailing space while matching",
    );
}

#[test]
fn an_effective_target_root_folds_roots_containing_token_text() {
    let seen = "error: feature file not found: /cache/$WORKSPACE/target-build/tests/trybuild/rstest-bdd/x.feature";
    assert_eq!(
        normalize_effective_target_root(
            NormalizerInput::from(seen),
            Some("/cache/$WORKSPACE/target-build"),
        ),
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
        "a physical directory containing token text must still fold",
    );
}

#[rstest]
#[case::drive_root(
    r"C:\cache\target\tests\trybuild\rstest-bdd\x.feature",
    r"C:\cache\target",
    "$WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature"
)]
#[case::mixed_separators(
    "/cache/target/tests/trybuild/rstest-bdd\\x.feature",
    "/cache/target",
    "$WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature"
)]
fn an_effective_target_root_folds_windows_and_mixed_spellings(
    #[case] seen: &str,
    #[case] root: &str,
    #[case] expected: &str,
) {
    assert_eq!(
        normalize_effective_target_root(NormalizerInput::from(seen), Some(root)),
        expected,
        "Windows and mixed separator variants must fold consistently",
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
    let expected = normalize_target_paths(NormalizerInput::from(EXPECTED), None, None);
    let actual = normalize_target_paths(
        NormalizerInput::from(seen),
        Some(OsString::from("/work/rstest-bdd/target")),
        Some("/home/runner/.cache/mbx/targets/v1/abc"),
    );
    assert_eq!(actual, expected, "physical wrapper root must fold");
}

#[test]
fn path_only_normalization_unifies_windows_line_endings() {
    let seen = concat!(
        "error: feature file not found: /cache/target/tests/trybuild/rstest-bdd/x.feature\r\n",
        " --> tests/fixtures_macros/scenario_missing_file.rs:6:1\r\n",
    );
    let expected = concat!(
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature\n",
        " --> tests/fixtures_macros/scenario_missing_file.rs:6:1\n",
    );
    assert_eq!(
        normalize_target_paths(
            NormalizerInput::from(seen),
            Some(OsString::from("/cache/target")),
            Some("/cache/target"),
        ),
        expected,
        "normalizing a path-only diagnostic must not depend on the host's line endings",
    );
}

use proptest::prelude::*;

proptest! {
    #[test]
    fn folding_is_idempotent_for_arbitrary_text(
        input in any::<String>(),
        root in "/[a-z]{1,8}(/[a-z]{1,8}){0,3}",
    ) {
        let once = normalize_effective_target_root(
            NormalizerInput::from(input.as_str()),
            Some(root.as_str()),
        );
        let twice = normalize_effective_target_root(
            NormalizerInput::from(once.as_str()),
            Some(root.as_str()),
        );
        prop_assert_eq!(
            twice,
            once,
            "applying the effective-root normalizer twice must equal applying it once"
        );
    }

    #[test]
    fn folding_is_idempotent_for_generated_staged_paths(
        root in "/[a-z]{1,8}(/[a-z]{1,8}){0,3}",
        tail in "[a-zA-Z0-9._/-]{0,40}",
    ) {
        let input = format!("{root}/tests/trybuild/rstest-bdd/{tail}");
        let once = normalize_effective_target_root(
            NormalizerInput::from(input.as_str()),
            Some(root.as_str()),
        );
        let twice = normalize_effective_target_root(
            NormalizerInput::from(once.as_str()),
            Some(root.as_str()),
        );
        prop_assert_eq!(
            twice,
            once,
            "applying the normalizer twice to a generated staged path must be stable"
        );
    }

    #[test]
    fn unrelated_text_is_unchanged_for_generated_roots(
        input in "[a-zA-Z0-9./_:-]{0,80}",
        root in "/[a-z]{1,8}(/[a-z]{1,8}){0,3}",
    ) {
        let staged = format!("{root}/tests/trybuild");
        let normalized =
            normalize_effective_target_root(NormalizerInput::from(input.as_str()), Some(root.as_str()));
        if !input.contains(&staged) {
            prop_assert_eq!(
                normalized,
                input,
                "text without a staged path under the root must remain unchanged"
            );
        }
    }

    #[test]
    fn sibling_and_tail_boundaries_are_preserved(
        root in "/[a-z]{1,8}(/[a-z]{1,8}){0,3}",
        suffix in "[a-z0-9]{1,8}",
    ) {
        let sibling = format!("{root}{suffix}/tests/trybuild/rstest-bdd/x.feature");
        let tail_suffix = format!("{root}/tests/trybuild{suffix}/x.feature");
        for seen in [sibling, tail_suffix] {
            prop_assert_eq!(
                normalize_effective_target_root(
                    NormalizerInput::from(seen.as_str()),
                    Some(root.as_str()),
                ),
                seen.clone(),
                "paths that only prefix or suffix the staging boundary must stay unchanged"
            );
        }
    }

    #[test]
    fn slash_spellings_agree_for_generated_staged_paths(
        segments in proptest::collection::vec("[a-z]{1,8}", 1..5),
        tail in "[a-zA-Z0-9._-]{0,20}",
    ) {
        let root = format!("/{}", segments.join("/"));
        let backslash_root = root.replace('/', "\\");
        let slash_seen = format!("{root}/tests/trybuild/rstest-bdd/{tail}");
        let backslash_seen = format!("{backslash_root}\\tests\\trybuild\\rstest-bdd\\{tail}");
        let slash_result = normalize_effective_target_root(
            NormalizerInput::from(slash_seen.as_str()),
            Some(root.as_str()),
        );
        let backslash_result = normalize_effective_target_root(
            NormalizerInput::from(backslash_seen.as_str()),
            Some(root.as_str()),
        );
        prop_assert_eq!(
            slash_result,
            backslash_result,
            "slash and backslash staged spellings must normalize to the same path"
        );
    }

    #[test]
    fn mixed_separator_staged_paths_fold(root in "/[a-z]{1,8}(/[a-z]{1,8}){0,3}") {
        let input = format!("{root}\\tests\\trybuild\\rstest-bdd\\x.feature");
        prop_assert_eq!(
            normalize_effective_target_root(NormalizerInput::from(input.as_str()), Some(root.as_str())),
            "$WORKSPACE/target/tests/trybuild/rstest-bdd/x.feature",
            "backslash-staged paths under the physical root must fold to the shared token"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_real_cargo_wrapper_symlink_diagnostic_normalizes_for_the_snapshot() -> std::io::Result<()> {
    use std::{fs, process::Command};

    use rstest_bdd_harness::nested_cargo;

    let directory = tempfile::tempdir()?;
    let cache = directory.path().join("cache");
    let crate_root = cache.join("tests/trybuild/rstest-bdd");
    fs::create_dir_all(crate_root.join("src"))?;
    fs::write(crate_root.join("Cargo.toml"), NESTED_CRATE_MANIFEST)?;
    fs::write(crate_root.join("src/lib.rs"), NESTED_CRATE_LIB)?;
    let lexical_target = wrapper_target_link(&directory, &crate_root)?;
    let mut command = Command::new("cargo");
    command
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TERM_COLOR", "never")
        .current_dir(&crate_root)
        .args(["check", "--offline", "--color=never", "--target-dir"])
        .arg(&lexical_target);
    let output = nested_cargo::run_bounded_with_timeout(
        &mut command,
        nested_cargo::PREPARATION_COMMAND_TIMEOUT,
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let raw = stderr
        .lines()
        .find(|line| line.starts_with("error: feature file not found: "))
        .ok_or_else(|| {
            std::io::Error::other(format!("cargo emitted no feature diagnostic: {stderr}"))
        })?;
    let effective_root = fs::canonicalize(&cache)?;
    let normalized = normalize_target_paths(
        NormalizerInput::from(raw),
        Some(lexical_target.as_os_str().to_os_string()),
        effective_root.to_str(),
    );
    assert_eq!(
        normalized,
        "error: feature file not found: $WORKSPACE/target/tests/trybuild/rstest-bdd/tests/features/x.feature",
        "a real wrapper symlink diagnostic must fold to the snapshot path",
    );
    Ok(())
}

/// Minimal generated crate manifest used by the symlink regression.
#[cfg(unix)]
const NESTED_CRATE_MANIFEST: &str = "[package]\nname = \"rstest-bdd-tests\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n";

/// Generated crate source that emits the manifest path, as the macro does.
#[cfg(unix)]
const NESTED_CRATE_LIB: &str = "const _: () = compile_error!(concat!(\"feature file not found: \", env!(\"CARGO_MANIFEST_DIR\"), \"/tests/features/x.feature\"));\n";

/// Create the lexical `target` link pointing at the physical nested crate.
#[cfg(unix)]
fn wrapper_target_link(
    directory: &tempfile::TempDir,
    crate_root: &std::path::Path,
) -> std::io::Result<std::path::PathBuf> {
    let lexical_target = directory.path().join("target");
    std::fs::create_dir_all(lexical_target.join("tests/trybuild"))?;
    std::os::unix::fs::symlink(crate_root, lexical_target.join("tests/trybuild/rstest-bdd"))?;
    Ok(lexical_target)
}
