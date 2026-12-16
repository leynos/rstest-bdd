//! Unit tests for the bounded run's drain policy.
//!
//! The Windows job-notification drain and the `Spawned::try_wait` completion
//! query cannot run on a Linux host, but the *policy* that wraps them can: the
//! drain step is an injectable closure, so these tests exercise the same
//! [`DrainState`] the Windows build runs. They pin two promises the Windows
//! lane only exercises implicitly — a failing drain keeps polling to the
//! leader's exit, and its warning is emitted once per failure transition
//! rather than on every poll.

use std::io;

use super::DrainState;

/// A drain that always fails, so the test drives the logged-failure path.
fn always_failing() -> io::Result<()> { Err(io::Error::other("injected drain failure")) }

#[test]
fn drain_state_logs_once_per_failure_transition() {
    // A persistent failure must warn on the first poll and then stay quiet;
    // a success must re-arm the warning for the next failure. The observable
    // is `was_failing`, which is exactly what gates the `tracing::warn!`.
    // A successful drain is written as an inline closure: a named `fn`
    // returning a constant `Ok(())` is an always-`Ok` wrapper that Clippy
    // rejects as `unnecessary_wraps`.
    let mut state = DrainState::new();
    state.step(always_failing);
    assert!(
        state.was_failing,
        "the first failing drain must set the transition flag"
    );
    state.step(always_failing);
    assert!(
        state.was_failing,
        "a second consecutive failure must not clear the flag, so the warning is not repeated"
    );
    state.step(|| Ok(()));
    assert!(
        !state.was_failing,
        "a successful drain must re-arm the warning for a later failure"
    );
    state.step(always_failing);
    assert!(
        state.was_failing,
        "a failure after a success must set the flag again, so the warning is not lost"
    );
}

#[test]
fn drain_state_swallows_the_error() {
    // The policy is that a drain failure is bookkeeping, not a child failure:
    // `step` returns unit and cannot propagate the error to the caller, so a
    // persistent failure still records the transition and leaves the poll loop
    // free to continue. The signature itself is the compile-time proof that
    // the `Result` does not escape; the assertion pins the recorded state.
    let mut state = DrainState::new();
    state.step(always_failing);
    assert!(
        state.was_failing,
        "a swallowed drain error must still be reflected in the transition flag"
    );
}

#[test]
fn a_successful_drain_never_sets_the_flag() {
    let mut state = DrainState::new();
    state.step(|| Ok(()));
    assert!(
        !state.was_failing,
        "a drain that always succeeds must never mark a failure"
    );
}
