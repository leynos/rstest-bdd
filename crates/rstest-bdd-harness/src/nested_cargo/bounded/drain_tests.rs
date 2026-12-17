//! Unit tests for the bounded run's per-poll drain policy.
//!
//! The Windows job-notification drain and the `Spawned::try_wait` completion
//! query cannot run on a Linux host, but the *policy* that wraps them can: the
//! drain and the status query are injected closures, so these tests exercise
//! the same `poll_after_drain` the Windows build runs. They pin three promises
//! the Windows lane only exercises implicitly — a failing drain keeps polling
//! to the leader's exit, its warning is emitted once per failure transition
//! rather than on every poll, and a drain failure never overrides the status
//! query's own result.

use std::{cell::Cell, io};

use super::poll_after_drain;

/// A drain that always fails, so the test drives the logged-failure path.
fn always_failing() -> io::Result<()> { Err(io::Error::other("injected drain failure")) }

/// A status query that reports the child as still running.
fn still_running() -> io::Result<Option<()>> { Ok(None) }

/// A status query that reports the child as exited, carrying `value`.
fn exited<T>(value: T) -> impl FnOnce() -> io::Result<Option<T>> { move || Ok(Some(value)) }

#[test]
fn drain_failure_still_yields_the_query_result() {
    // A drain failure is bookkeeping, not a child outcome. Even when the drain
    // fails, the iteration must return the status query's own result so a
    // finished child is never turned into a `Failed` poll. A mutant that
    // returned `Err` from the drain path would fail here.
    let mut was_failing = false;
    let result = poll_after_drain(&mut was_failing, always_failing, exited(42_u8));
    assert_eq!(
        result.ok().flatten(),
        Some(42),
        "a failed drain must not override the status query's successful result"
    );
    assert!(
        was_failing,
        "the failed drain must still be recorded for the warning"
    );
}

#[test]
fn drain_runs_before_the_status_query() {
    // The drain must run first: the query observes the flag the drain set. A
    // mutant that queried before draining would see `false`. `Cell` lets both
    // closures touch the flag without a borrow conflict.
    let drained = Cell::new(false);
    let mut was_failing = false;
    let result = poll_after_drain(
        &mut was_failing,
        || {
            drained.set(true);
            Ok(())
        },
        || Ok(Some(drained.get())),
    );
    assert_eq!(
        result.ok().flatten(),
        Some(true),
        "the status query must run after the drain, seeing its effect"
    );
}

#[test]
fn drain_warns_once_per_failure_transition() {
    // A persistent failure must warn on the first poll and then stay quiet;
    // a success must re-arm the warning for the next failure. The observable
    // is `was_failing`, which is exactly what gates the `tracing::warn!`.
    let mut was_failing = false;
    poll_after_drain(&mut was_failing, always_failing, still_running).expect("query never fails");
    assert!(
        was_failing,
        "the first failing drain must set the transition flag"
    );
    poll_after_drain(&mut was_failing, always_failing, still_running).expect("query never fails");
    assert!(
        was_failing,
        "a second consecutive failure must not clear the flag, so the warning is not repeated"
    );
    poll_after_drain(&mut was_failing, || Ok(()), still_running).expect("query never fails");
    assert!(
        !was_failing,
        "a successful drain must re-arm the warning for a later failure"
    );
    poll_after_drain(&mut was_failing, always_failing, still_running).expect("query never fails");
    assert!(
        was_failing,
        "a failure after a success must set the flag again, so the warning is not lost"
    );
}

#[test]
fn a_successful_drain_never_sets_the_flag() {
    let mut was_failing = false;
    poll_after_drain(&mut was_failing, || Ok(()), still_running).expect("query never fails");
    assert!(
        !was_failing,
        "a drain that always succeeds must never mark a failure"
    );
}

#[test]
fn a_failing_status_query_is_reported() {
    // The query's own error is the one that ends the wait; the drain's policy
    // does not mask it.
    let mut was_failing = false;
    let result = poll_after_drain(
        &mut was_failing,
        || Ok(()),
        || Err::<Option<()>, _>(io::Error::other("injected query failure")),
    );
    assert!(
        result.is_err(),
        "a failing status query must surface its error to the caller"
    );
}
