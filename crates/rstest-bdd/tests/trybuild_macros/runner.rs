//! Environment orchestration for the trybuild integration run.
//!
//! The run's environment (`CARGO_TARGET_DIR` set, `RUST_BACKTRACE` removed) is
//! given to a child copy of the test binary by `scoped_child`; this process's
//! own environment is never changed.
//!
//! This private module owns the single serialized test entrypoint. Fixture
//! paths and snapshot guards remain in `staging`; individual test groups stay
//! in the parent module so this boundary is not reused as general test setup.

use std::{env, ffi::OsString, io};

use camino::Utf8Path;

use super::{
    lint,
    normalized,
    run_conditional_ambiguous_step_test,
    run_conditional_ordering_tests,
    run_failing_macro_tests,
    run_failing_ui_tests,
    run_feature_tracking_test,
    run_passing_macro_tests,
    run_passing_ui_tests,
    scoped_child,
    staging,
    tracking,
};

/// Resolve the physical target root and run normalized feature-loader
/// diagnostics against committed snapshots.
///
/// Target-path diagnostics fold paths under the resolved root's trybuild
/// staging tree to the shared token, while parse-error diagnostics also apply
/// the wider fixture-path normalizer. `target_dir` is the injected
/// `CARGO_TARGET_DIR` spelling passed to those normalizers.
///
/// The redirected-root regression calls this same composition helper so its
/// wrapper root is resolved and folded by the runner path rather than by a
/// separate test copy.
///
/// # Errors
///
/// Returns target-root resolution, snapshot I/O, or diagnostic mismatch errors.
pub(crate) fn run_normalized_macro_diagnostics(
    target_directory: &Utf8Path,
    target_dir: Option<&OsString>,
) -> io::Result<()> {
    let effective_root = staging::effective_target_root(target_directory)?;
    normalized::run_macro_diagnostics(target_dir, Some(effective_root.as_str()))
}

/// Run selected feature-loader diagnostics with the same target-root path
/// normalizer composition as [`run_normalized_macro_diagnostics`].
///
/// The redirected-root regression passes the missing-file fixture, and each
/// comparison covers the complete diagnostic against its committed `.stderr`
/// snapshot.
///
/// # Errors
///
/// Returns target-root resolution, snapshot I/O, or diagnostic mismatch errors.
#[cfg(unix)]
pub(crate) fn run_redirected_root_diagnostics(
    target_directory: &Utf8Path,
    target_dir: Option<&OsString>,
    cases: &[&str],
) -> io::Result<()> {
    let _snapshot_guard = staging::stage_target_root_snapshots()?;
    let effective_root = staging::effective_target_root(target_directory)?;
    normalized::run_path_only_diagnostics(target_dir, Some(effective_root.as_str()), cases)
}

#[test]
#[serial_test::serial(trybuild_target_directory)]
fn step_macros_compile() -> io::Result<()> {
    // This test spawns `cargo` (through `trybuild` and `cargo clippy`). On
    // Windows, nextest wraps test binaries in Job Objects and those child
    // processes inherit the write end of nextest's capture pipe, which never
    // closes; see "nextest on Windows: trybuild deadlock" in
    // `docs/developers-guide.md`. Skip only on that platform combination so
    // the fixtures still run under nextest everywhere else. The
    // `rstest-bdd::trybuild_macros` test group in `.config/nextest.toml`
    // keeps this binary from running alongside other cargo-spawning tests.
    if cfg!(windows) && env::var_os("NEXTEST_RUN_ID").is_some() {
        return Ok(());
    }
    // Prevent RUST_BACKTRACE from contaminating compiler diagnostic output.
    // Trybuild snapshots are compared verbatim; CI's `RUST_BACKTRACE=short`
    // injects backtrace fragments on Windows MSVC that diverge from the
    // Linux-generated snapshots. Trybuild tests are about structured
    // diagnostics, not runtime backtraces.
    //
    // The removal and the target directory below are applied to a child copy
    // of this test binary (`scoped_child::run_scoped`), not to this process.
    let crate_root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = crate_root
        .parent()
        .and_then(Utf8Path::parent)
        .expect("workspace root must be two levels above the manifest directory");
    let target_directory = staging::trybuild_target_directory(workspace_root);

    // Trybuild asks Cargo metadata for its target root. Cargo does not expose
    // an outer `--target-dir` flag to this test process, so explicitly pass
    // the running test's root to trybuild's nested Cargo invocations.
    //
    // The two cold dependency graphs are compiled by the
    // `nested_fixture_preparation` test before this one is scheduled. Under
    // nextest a missing or stale stamp fails here with the command that
    // prepares it, rather than making this deadline pay for a cold build;
    // under plain `cargo test` the gate prepares lazily under its own lock.
    scoped_child::run_scoped(
        concat!(module_path!(), "::step_macros_compile"),
        &target_directory,
        || {
            super::preparation::ensure_prepared(&target_directory)?;
            let _target_root_snapshots = staging::stage_target_root_snapshots()?;
            // Read the injected target directory once at this composition
            // boundary and pass it down; the normalizers themselves never
            // touch the ambient environment.
            let target_dir = env::var_os("CARGO_TARGET_DIR");
            let t = trybuild::TestCases::new();

            run_passing_macro_tests(&t);
            #[cfg(windows)]
            let alternate_root = staging::stage_unrelatable_feature_root()?;
            run_failing_macro_tests(&t);
            run_normalized_macro_diagnostics(&target_directory, target_dir.as_ref())?;
            // POSIX absolute paths share `/`. Windows exercises D4 only when
            // the staged C: fixture differs from trybuild's target drive.
            #[cfg(windows)]
            if alternate_root.is_some() {
                use super::{MacroFixtureCase, macros_fixture};
                t.compile_fail(
                    macros_fixture(MacroFixtureCase::from("scenario_unrelatable_path.rs"))
                        .as_std_path(),
                );
            }
            run_passing_ui_tests(&t);
            run_failing_ui_tests(&t)?;
            lint::run_lint_ui_tests()?;
            run_conditional_ordering_tests(&t, target_dir.as_ref())?;
            run_conditional_ambiguous_step_test(&t);
            run_feature_tracking_test(&t);
            // `TestCases` runs its queued fixtures from `Drop`; inspect dep-info
            // only after the tracking fixture's dep-info is the final artefact.
            // The instant is captured first so the inspection can tell this
            // run's dep-info from one an earlier run left behind.
            let run_started = std::time::SystemTime::now();
            drop(t);
            tracking::assert_trybuild_tracking_registered_in_dep_info(run_started);
            Ok(())
        },
    )
}
