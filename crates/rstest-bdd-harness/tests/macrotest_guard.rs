//! The macrotest refresh route's public boundary, exercised in child processes.
//!
//! `snapshot_refresh_is_enabled` reads the process environment and spawns
//! `cargo`, so both the offline refusal and a probe-spawn failure are tested by
//! re-executing this test binary with a controlled environment: the parent
//! cannot change its own environment for one test without affecting every other
//! test in the binary.
//!
//! Removing the refusal guard, or inverting it, makes the refusal child's
//! `catch_unwind` return `Ok`. Mapping the spawn error back to `Ok(false)`
//! makes the probe-failure child observe a value instead of an error. Either
//! change fails its test.

use std::{
    io,
    process::{Command, Output},
};

use rstest_bdd_harness::macrotest_support::snapshot_refresh_is_enabled;

/// Marks the re-executed child, so one test body can play both parts.
const CHILD_MARKER: &str = "RSTEST_BDD_MACROTEST_GUARD_CHILD";

/// The refusal test's name, for the child's `--exact` filter.
const REFUSAL_TEST: &str = "an_opted_in_run_without_offline_mode_refuses";

/// The probe-failure test's name, for the child's `--exact` filter.
const PROBE_FAILURE_TEST: &str = "an_opted_in_run_whose_probe_cannot_spawn_reports_the_error";

#[test]
fn an_opted_in_run_without_offline_mode_refuses() {
    if is_child() {
        let outcome = std::panic::catch_unwind(snapshot_refresh_is_enabled);
        assert!(
            outcome.is_err(),
            "an opted-in run with `CARGO_NET_OFFLINE=false` must refuse rather \
             than skip the snapshots it was asked to compare"
        );
        return;
    }

    let output = run_child(REFUSAL_TEST, |command| {
        command.env("CARGO_NET_OFFLINE", "false");
    })
    .expect("spawn the child test process");

    assert_child_passed(&output, "the refusal");
}

#[test]
fn an_opted_in_run_whose_probe_cannot_spawn_reports_the_error() {
    if is_child() {
        let error = snapshot_refresh_is_enabled()
            .expect_err("a probe that cannot spawn must not report an unavailable command");
        assert_eq!(
            error.kind(),
            io::ErrorKind::NotFound,
            "the public boundary must surface the spawn error unchanged: {error}"
        );
        return;
    }

    // An empty directory on `PATH` makes `Command::new("cargo")` fail to spawn,
    // which is the error the old `is_ok_and` probe converted into `false`.
    let empty = tempfile::tempdir().expect("an empty executable search path");
    let output = run_child(PROBE_FAILURE_TEST, |command| {
        command
            .env("CARGO_NET_OFFLINE", "true")
            .env("PATH", empty.path());
    })
    .expect("spawn the child test process");

    assert_child_passed(&output, "the probe failure");
}

/// Whether this process is the re-executed child.
fn is_child() -> bool { std::env::var_os(CHILD_MARKER).is_some() }

/// Re-execute this test binary for `test_name` with the marker and opt-in set.
///
/// The caller supplies the settings each child needs beyond the opt-in and the
/// marker, so the parent's own environment is never mutated.
fn run_child(test_name: &str, configure: impl FnOnce(&mut Command)) -> io::Result<Output> {
    let executable = std::env::current_exe()?;
    let mut command = Command::new(executable);
    command
        .args(["--exact", test_name, "--nocapture"])
        .env(CHILD_MARKER, "1")
        .env("RSTEST_BDD_RUN_MACROTEST", "1");
    configure(&mut command);
    command.output()
}

/// Assert that the child observed `what` and exited successfully.
fn assert_child_passed(output: &Output, what: &str) {
    assert!(
        output.status.success(),
        "the child must observe {what}; it exited {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
