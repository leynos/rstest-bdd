//! The macrotest refresh route refuses an opted-in run that is not offline.
//!
//! The decision is exercised through the public `snapshot_refresh_is_enabled`,
//! in a child process, because it reads the process environment: the parent
//! cannot set `CARGO_NET_OFFLINE=false` for itself without mutating the shared
//! environment, and the guard's whole purpose is what happens when that value
//! is not `true`.
//!
//! Removing the guard, or inverting it, makes the child's `catch_unwind`
//! return `Ok` and fails this test — which is the point: the route must not
//! degrade into a silent skip.

use std::process::Command;

use rstest_bdd_harness::macrotest_support::snapshot_refresh_is_enabled;

/// Marks the re-executed child, so one test body can play both parts.
const CHILD_MARKER: &str = "RSTEST_BDD_MACROTEST_GUARD_CHILD";

/// The name of the test, for the child's `--exact` filter.
const TEST_NAME: &str = "an_opted_in_run_without_offline_mode_refuses";

#[test]
fn an_opted_in_run_without_offline_mode_refuses() {
    if std::env::var_os(CHILD_MARKER).is_some() {
        let outcome = std::panic::catch_unwind(snapshot_refresh_is_enabled);
        assert!(
            outcome.is_err(),
            "an opted-in run with `CARGO_NET_OFFLINE=false` must refuse rather \
             than skip the snapshots it was asked to compare"
        );
        return;
    }

    let executable = std::env::current_exe().expect("the test binary path");
    let output = Command::new(executable)
        .args(["--exact", TEST_NAME, "--nocapture"])
        .env(CHILD_MARKER, "1")
        .env("RSTEST_BDD_RUN_MACROTEST", "1")
        .env("CARGO_NET_OFFLINE", "false")
        .output()
        .expect("spawn the child test process");

    assert!(
        output.status.success(),
        "the child must observe the refusal; it exited {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
