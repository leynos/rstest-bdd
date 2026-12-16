//! Unit tests for the bounded run's drain policy.
//!
//! The Windows job-notification drain and the `Spawned::try_wait` completion
//! query cannot run on a Linux host, but the *policy* that wraps them can: the
//! drain step is an injectable closure, so these tests exercise the same
//! `drain_step` the Windows build runs. They pin two promises the Windows lane
//! only exercises implicitly — a failing drain keeps polling to the leader's
//! exit, and its warning is emitted once per failure transition rather than on
//! every poll.

use std::io;

use super::drain_step;

/// A drain that always fails, so the test drives the logged-failure path.
fn always_failing() -> io::Result<()> { Err(io::Error::other("injected drain failure")) }

/// A drain that always succeeds, so the test can re-arm the warning.
fn always_ok() -> io::Result<()> { Ok(()) }

#[test]
fn drain_step_logs_once_per_failure_transition() {
    // A persistent failure must warn on the first poll and then stay quiet;
    // a success must re-arm the warning for the next failure. The observable
    // is the returned transition flag, which is exactly what gates the
    // `tracing::warn!` in `drain_step`.
    let mut failing = false;
    drain_step(always_failing, &mut failing);
    assert!(
        failing,
        "the first failing drain must set the transition flag"
    );
    drain_step(always_failing, &mut failing);
    assert!(
        failing,
        "a second consecutive failure must not clear the flag, so the warning is not repeated"
    );
    drain_step(always_ok, &mut failing);
    assert!(
        !failing,
        "a successful drain must re-arm the warning for a later failure"
    );
    drain_step(always_failing, &mut failing);
    assert!(
        failing,
        "a failure after a success must set the flag again, so the warning is not lost"
    );
}

#[test]
fn drain_step_swallows_the_error() {
    // The policy is that a drain failure is bookkeeping, not a child failure:
    // `drain_step` returns unit and cannot propagate the error to the caller.
    // Binding the call to `()` proves the signature drops the `Result`, and the
    // transition flag still records the failure for the warning.
    let mut failing = false;
    let produced: () = drain_step(always_failing, &mut failing);
    drop(produced);
    assert!(
        failing,
        "a swallowed drain error must still be reflected in the transition flag"
    );
}

#[test]
fn a_successful_drain_never_sets_the_flag() {
    let mut failing = false;
    drain_step(always_ok, &mut failing);
    assert!(
        !failing,
        "a drain that always succeeds must never mark a failure"
    );
}
