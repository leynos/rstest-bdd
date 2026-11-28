//! A timed-out nested command takes its descendants with it.

use std::{
    process::Command,
    time::{Duration, Instant},
};

use rstest_bdd_harness::nested_cargo::run_bounded_with_timeout;

/// Whether the process is gone: absent, or a zombie waiting to be reaped.
fn process_has_stopped(pid: &str) -> std::io::Result<bool> {
    let listing = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()?;
    let state = String::from_utf8_lossy(&listing.stdout);
    match listing.status.code() {
        Some(0) => Ok(state.trim_start().starts_with('Z')),
        // `ps -p` exits 1 with no output when no such process exists; any
        // other failure is the probe's, not evidence of anything.
        Some(1) if state.trim().is_empty() && listing.stderr.is_empty() => Ok(true),
        _ => Err(std::io::Error::other(format!(
            "ps failed ({:?}): {}",
            listing.status,
            String::from_utf8_lossy(&listing.stderr)
        ))),
    }
}

#[test]
fn run_bounded_kills_the_descendants_of_a_timed_out_child() {
    // The shell prints its grandchild's pid, then waits on it. Killing only the
    // shell would leave the `sleep` running, holding whatever it inherited.
    // The probe is validated against a process known to be alive (this one)
    // before its "gone" answer is believed.
    assert!(
        !process_has_stopped(&std::process::id().to_string()).expect("ps can probe a live process"),
        "the probe must report this running test process as alive"
    );
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "sleep 60 & echo grandchild=$!; wait"]);
    let error = run_bounded_with_timeout(&mut cmd, Duration::from_millis(500))
        .expect_err("the child outlives the bound");
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    let message = error.to_string();
    let pid = message
        .split("grandchild=")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("the grandchild's pid must be captured: {message}"));
    let deadline = Instant::now() + Duration::from_secs(10);
    let stopped = || process_has_stopped(pid).expect("ps can probe the process");
    while !stopped() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        stopped(),
        "the grandchild {pid} must stop with its parent: {message}"
    );
}
