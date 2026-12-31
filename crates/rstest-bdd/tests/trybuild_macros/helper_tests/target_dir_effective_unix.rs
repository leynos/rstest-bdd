//! Unit-level real Cargo wrapper symlink regression for effective target-root
//! folding.

#[cfg(unix)]
mod unix {
    //! Unix-only real Cargo diagnostic normalizer unit test.

    // The synthetic crate below exercises `normalize_target_paths` directly
    // after a real nested Cargo run; the full runner-path regression lives in
    // `helper_tests/target_dir_effective_runner_unix.rs`.

    use std::{fs, path::Path as StdPath};

    use rstest_bdd_harness::nested_cargo;

    use crate::wrappers::{NormalizerInput, normalize_target_paths};

    /// Minimal generated crate manifest used by the symlink regression.
    const NESTED_CRATE_MANIFEST: &str = "[package]\nname = \"rstest-bdd-tests\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n";

    /// Generated crate source that emits the manifest path, as the macro does.
    const NESTED_CRATE_LIB: &str = "const _: () = compile_error!(concat!(\"feature file not found: \", env!(\"CARGO_MANIFEST_DIR\"), \"/tests/features/x.feature\"));\n";

    #[test]
    fn a_real_cargo_wrapper_symlink_diagnostic_normalizes_for_the_snapshot() -> std::io::Result<()>
    {
        let directory = tempfile::tempdir()?;
        let cache = directory.path().join("cache");
        let crate_root = cache.join("tests/trybuild/rstest-bdd");
        fs::create_dir_all(crate_root.join("src"))?;
        fs::write(crate_root.join("Cargo.toml"), NESTED_CRATE_MANIFEST)?;
        fs::write(crate_root.join("src/lib.rs"), NESTED_CRATE_LIB)?;
        let lexical_target = wrapper_target_link(&directory, &crate_root)?;
        let environment = nested_cargo::build_child_env(
            &crate_root,
            nested_cargo::ProfileDestination::ChildScratch,
        )?;
        let mut command = nested_cargo::cargo_command(&environment, &crate_root);
        command
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TERM_COLOR", "never")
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

    /// Create the lexical `target` link pointing at the physical nested crate.
    fn wrapper_target_link(
        directory: &tempfile::TempDir,
        crate_root: &StdPath,
    ) -> std::io::Result<std::path::PathBuf> {
        let lexical_target = directory.path().join("target");
        fs::create_dir_all(lexical_target.join("tests/trybuild"))?;
        std::os::unix::fs::symlink(crate_root, lexical_target.join("tests/trybuild/rstest-bdd"))?;
        Ok(lexical_target)
    }
}
