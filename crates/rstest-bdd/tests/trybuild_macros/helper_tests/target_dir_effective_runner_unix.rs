//! Runner-level regression for a wrapper-redirected trybuild target root.

#[cfg(unix)]
mod unix {
    //! Unix-only wrapper symlink regression through the runner diagnostics.

    use std::{env, ffi::OsStr, fs, io, os::unix::fs::PermissionsExt as _};

    use camino::{Utf8Path, Utf8PathBuf};

    use crate::{preparation, runner, scoped_child, staging};

    const CASE_TEST: &str = concat!(
        module_path!(),
        "::wrapper_target_symlink_missing_file_matches_committed_snapshot"
    );
    const MISSING_FILE_FIXTURE: &str = "scenario_missing_file.rs";
    const SHIM_NAME: &str = "cargo-wrapper-shim.sh";
    /// Env var naming the already-warm nested trybuild target to reuse.
    const WARM_NESTED_TARGET: &str = "RSTEST_BDD_WARM_NESTED_TARGET";
    /// Env var naming the real Cargo binary the shim delegates to.
    const REAL_CARGO: &str = "RSTEST_BDD_REAL_CARGO";
    // The shim keeps the wrapper's lexical `target` placement while pinning
    // nested compilation to the warm trybuild tree. Trybuild calls `clean`
    // before each fixture; returning early avoids rebuilding the dependency
    // graph while still letting the compiler emit the diagnostics under test.
    const SHIM_SOURCE: &str = r#"#!/bin/sh
if [ "${1-}" = "metadata" ]; then
  exec "$RSTEST_BDD_REAL_CARGO" "$@"
fi
for argument in "$@"; do
  if [ "$argument" = "clean" ]; then
    exit 0
  fi
done
CARGO_TARGET_DIR="$RSTEST_BDD_WARM_NESTED_TARGET" exec "$RSTEST_BDD_REAL_CARGO" "$@"
"#;

    /// A Cargo wrapper shim writing through the caller's wrapper and target.
    fn cargo_wrapper_environment<'a>(
        shim: &'a OsStr,
        real_cargo: &'a OsStr,
        warm_nested: &'a Utf8Path,
    ) -> [scoped_child::EnvOverride<'a>; 3] {
        [
            scoped_child::EnvOverride::new("CARGO", shim),
            scoped_child::EnvOverride::new(REAL_CARGO, real_cargo),
            scoped_child::EnvOverride::new(WARM_NESTED_TARGET, OsStr::new(warm_nested.as_str())),
        ]
    }

    #[test]
    #[serial_test::serial(trybuild_target_directory)]
    fn wrapper_target_symlink_missing_file_matches_committed_snapshot() -> io::Result<()> {
        if scoped_child::is_scoped_child() {
            return run_in_redirected_workspace();
        }
        let crate_root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
        let workspace_root = crate_root
            .parent()
            .and_then(Utf8Path::parent)
            .ok_or_else(|| io::Error::other("workspace root must exist"))?;
        let warm_target = staging::trybuild_target_directory(workspace_root);
        // A prepared tree is only a warm-start optimisation for this
        // regression; the test's assertion is the redirected-root diagnostic.
        // Building the nested tree on demand keeps the test runnable as a
        // single filtered ordinary `cargo test` invocation.
        preparation::ensure_prepared(&warm_target)?;
        run_with_wrapper_target(&warm_target)
    }

    fn run_with_wrapper_target(warm_target: &Utf8Path) -> io::Result<()> {
        let physical = fs::canonicalize(warm_target.as_std_path())?;
        let physical = Utf8PathBuf::from_path_buf(physical).map_err(|path| {
            io::Error::other(format!("physical target is not UTF-8: {}", path.display()))
        })?;
        let directory = tempfile::tempdir()?;
        let workspace =
            Utf8PathBuf::from_path_buf(directory.path().join("workspace")).map_err(|path| {
                io::Error::other(format!("temp path is not UTF-8: {}", path.display()))
            })?;
        fs::create_dir_all(&workspace)?;
        let alias_target = workspace.join("target");
        std::os::unix::fs::symlink(&physical, &alias_target)?;
        let shim = directory.path().join(SHIM_NAME);
        fs::write(&shim, SHIM_SOURCE)?;
        let mut permissions = fs::metadata(&shim)?.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&shim, permissions)?;
        let warm_nested = warm_target.join("tests/trybuild");
        let real_cargo = OsStr::new(env!("CARGO"));
        let environment = cargo_wrapper_environment(shim.as_os_str(), real_cargo, &warm_nested);
        scoped_child::run_scoped_with_env(
            CASE_TEST,
            &alias_target,
            &environment,
            run_in_redirected_workspace,
        )
    }

    fn run_in_redirected_workspace() -> io::Result<()> {
        let target_dir = env::var_os("CARGO_TARGET_DIR")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing CARGO_TARGET_DIR"))?;
        let target_directory = Utf8PathBuf::from_path_buf(std::path::PathBuf::from(&target_dir))
            .map_err(|path| {
                io::Error::other(format!("target dir is not UTF-8: {}", path.display()))
            })?;
        runner::run_redirected_root_diagnostics(
            &target_directory,
            Some(&target_dir),
            &[MISSING_FILE_FIXTURE],
        )
    }
}
