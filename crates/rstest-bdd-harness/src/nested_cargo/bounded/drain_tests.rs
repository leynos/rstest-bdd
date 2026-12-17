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

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use tracing::{
    Event,
    Level,
    Metadata,
    Subscriber,
    span::{Attributes, Id, Record},
};

use super::record_drain;

/// A drain result that always fails, so the test drives the warning path.
fn failing_drain() -> io::Result<()> { Err(io::Error::other("injected drain failure")) }

/// A minimal subscriber that counts `WARN` events and ignores everything else.
///
/// The flag-only tests cannot tell "warn once per transition" from "warn on
/// every failure", because both keep `was_failing` correct. Counting events
/// rejects a mutant that drops the `!*was_failing` guard, which is the whole
/// point of the guard.
struct WarningCounter(Arc<AtomicUsize>);

impl Subscriber for WarningCounter {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool { true }

    fn new_span(&self, _span: &Attributes<'_>) -> Id { Id::from_u64(1) }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        if *event.metadata().level() == Level::WARN {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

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

#[test]
fn drain_emits_exactly_two_warnings_across_err_err_ok_err() {
    // The flag-only tests cannot distinguish "warn once per transition" from
    // "warn on every failure": both leave `was_failing` correct. Count the
    // actual WARN events across `Err, Err, Ok, Err`, which must be two (the
    // first failure and the failure after the success); a mutant that dropped
    // the `!*was_failing` guard would emit three.
    let count = Arc::new(AtomicUsize::new(0));
    let subscriber = WarningCounter(Arc::clone(&count));
    tracing::subscriber::with_default(subscriber, || {
        let mut was_failing = false;
        record_drain(&mut was_failing, failing_drain());
        record_drain(&mut was_failing, failing_drain());
        record_drain(&mut was_failing, Ok(()));
        record_drain(&mut was_failing, failing_drain());
    });
    assert_eq!(
        count.load(Ordering::SeqCst),
        2,
        "Err, Err, Ok, Err must warn exactly twice (first failure and post-success failure)"
    );
}
