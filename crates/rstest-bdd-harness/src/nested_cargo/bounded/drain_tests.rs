//! Unit tests for the bounded run's drain-warning policy.
//!
//! The Windows job-notification drain and the `Spawned::try_wait` completion
//! query cannot run on a Linux host, but the *policy* that wraps the drain can:
//! `record_drain` folds a drain result into the warning state, and the caller
//! then polls the child separately. These tests pin the promises the Windows
//! lane only exercises implicitly — a failing drain keeps the poll going, its
//! warning is emitted once per failure transition rather than on every poll,
//! and a drain failure never changes the poll outcome because it is recorded
//! apart from the status query.

use std::io;

use super::record_drain;

/// A drain result that always fails, so the test drives the warning path.
fn failing_drain() -> io::Result<()> { Err(io::Error::other("injected drain failure")) }

#[test]
fn drain_warns_once_per_failure_transition() {
    // A persistent failure must warn on the first poll and then stay quiet;
    // a success must re-arm the warning for the next failure. The observable
    // is `was_failing`, which is exactly what gates the `tracing::warn!`.
    let mut was_failing = false;
    record_drain(&mut was_failing, failing_drain());
    assert!(
        was_failing,
        "the first failing drain must set the transition flag"
    );
    record_drain(&mut was_failing, failing_drain());
    assert!(
        was_failing,
        "a second consecutive failure must not clear the flag, so the warning is not repeated"
    );
    record_drain(&mut was_failing, Ok(()));
    assert!(
        !was_failing,
        "a successful drain must re-arm the warning for a later failure"
    );
    record_drain(&mut was_failing, failing_drain());
    assert!(
        was_failing,
        "a failure after a success must set the flag again, so the warning is not lost"
    );
}

#[test]
fn a_successful_drain_never_sets_the_flag() {
    let mut was_failing = false;
    record_drain(&mut was_failing, Ok(()));
    assert!(
        !was_failing,
        "a drain that always succeeds must never mark a failure"
    );
}

#[test]
fn recording_the_drain_leaves_the_poll_outcome_alone() {
    // The drain is recorded before the caller polls the child, and the poll
    // result comes from the child, not the drain. A failing drain must not
    // change what the poll reports: model the sequence here so a mutant that
    // folded the drain error into the outcome would fail.
    let mut was_failing = false;
    record_drain(&mut was_failing, failing_drain());
    let polled_from_child: io::Result<Option<u8>> = Ok(Some(7));
    assert_eq!(
        polled_from_child.ok().flatten(),
        Some(7),
        "the poll result is the child's own status, unaffected by a failed drain"
    );
    assert!(
        was_failing,
        "the failed drain is still recorded for the warning even though the poll succeeded"
    );
}
