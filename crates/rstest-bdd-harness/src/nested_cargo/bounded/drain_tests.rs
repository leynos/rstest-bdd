//! Unit tests for the bounded run's wait loop and drain-warning policy.
//!
//! The Windows job-notification drain and `Spawned::try_wait` cannot run on a
//! Linux host, but the *loop* that wraps them — [`wait_loop`] — is generic over
//! the drain and the status query. These tests drive that real loop with a fake
//! child, so on every platform they pin the promises the Windows lane only
//! exercises implicitly: a failing drain keeps the loop polling and never turns
//! a finished child into `Failed`; the loop drains before each poll and returns
//! at the deadline when the child never exits; and its warning is emitted once
//! per failure transition. The fixed cases are readable regressions; the
//! `proptest` properties range over arbitrary drain-result sequences.

use std::{
    cell::{Cell, RefCell},
    io,
    process::ExitStatus,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use proptest::prelude::*;
use tracing::{
    Event,
    Level,
    Metadata,
    Subscriber,
    span::{Attributes, Id, Record},
};

use super::{Outcome, Wait, record_drain, wait_loop};

/// A zero grace so the loop's own timeout is the only bound under test.
const NO_SLEEP: Duration = Duration::from_millis(0);
/// A short bound, so a "never exits" fake still returns promptly as `TimedOut`.
const SHORT: Duration = Duration::from_millis(20);
/// How far a fake clock moves per read, so a few polls cross any short bound.
const CLOCK_STEP: Duration = Duration::from_secs(1);

/// A drain result that always fails, so the test drives the warning path.
fn failing_drain() -> io::Result<()> { Err(io::Error::other("injected drain failure")) }

/// A portable exited `ExitStatus` carrying `code`.
fn exited_status(code: u8) -> ExitStatus {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        ExitStatus::from_raw(i32::from(code) << 8)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt as _;
        ExitStatus::from_raw(u32::from(code))
    }
}

/// Whether an `Outcome` is `Exited` (never `Failed`).
fn is_exited(outcome: &Outcome) -> bool { matches!(outcome, Outcome::Exited(_)) }

/// A clock that never advances, so a poll sequence cannot race the deadline.
///
/// Scheduling delay between polls cannot trip `TimedOut` because the clock the
/// loop reads is frozen, which removes wall-clock dependence from the tests
/// that only care about which outcome or ordering occurs.
fn frozen_clock() -> impl FnMut() -> Instant {
    let now = Instant::now();
    move || now
}

/// A clock that moves `CLOCK_STEP` on every read.
///
/// A child that never exits crosses any short bound deterministically: the
/// first read sets the deadline and the next is already past it, with no
/// reliance on how long a poll or sleep takes.
fn advancing_clock() -> impl FnMut() -> Instant {
    let start = Instant::now();
    let mut reads = 0_u32;
    move || {
        let now = start + CLOCK_STEP * reads;
        reads += 1;
        now
    }
}

/// A minimal subscriber that counts `WARN` events and ignores everything else.
///
/// The flag-only view cannot tell "warn once per transition" from "warn on
/// every failure", because both keep the flag correct. Counting events rejects
/// a mutant that drops the `!*was_failing` guard, which is the point of the
/// guard.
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
fn failing_drain_with_a_finished_child_returns_exited() {
    // The child exits on the first poll. A failing drain must not change that:
    // the loop returns `Exited`, never `Failed`. The `Cell` is the fake child,
    // touched through the `&mut u8` reborrow so both closures stay borrow-clean.
    let mut child = 0_u8;
    let outcome = wait_loop(
        &mut child,
        SHORT,
        Wait {
            drain: |_child: &mut u8| failing_drain(),
            poll: |_child: &mut u8| Ok(Some(exited_status(0))),
            sleep: NO_SLEEP,
            now: frozen_clock(),
        },
    );
    assert!(
        is_exited(&outcome),
        "a failing drain must not turn a finished child into a non-Exited outcome"
    );
}

#[test]
fn failing_drain_with_a_running_child_times_out_rather_than_fails() {
    // The child never exits, so the loop reaches its deadline and reports
    // `TimedOut`. A failing drain must never produce `Failed`.
    let mut child = 0_u8;
    let outcome = wait_loop(
        &mut child,
        SHORT,
        Wait {
            drain: |_child: &mut u8| failing_drain(),
            poll: |_child: &mut u8| Ok(None),
            sleep: NO_SLEEP,
            now: advancing_clock(),
        },
    );
    assert!(
        matches!(outcome, Outcome::TimedOut),
        "a running child under a failing drain must time out, not fail"
    );
}

#[test]
fn a_status_error_is_reported_as_failed() {
    // The child's own query error is the only source of `Failed`; the drain's
    // outcome never masks it. This proves the three outcomes are distinct.
    let mut child = 0_u8;
    let outcome = wait_loop(
        &mut child,
        SHORT,
        Wait {
            drain: |_child: &mut u8| Ok(()),
            poll: |_child: &mut u8| Err(io::Error::other("injected query failure")),
            sleep: NO_SLEEP,
            now: frozen_clock(),
        },
    );
    assert!(
        matches!(outcome, Outcome::Failed(_)),
        "a failing status query must surface as Failed"
    );
}

#[test]
fn the_drain_runs_before_every_poll() {
    // The loop must drain before each poll. Count drain calls and poll calls
    // with `Cell` counters, and record the call order with a `RefCell` event
    // sequence. Equal counts alone would still pass if the loop polled first
    // and drained before handling the poll result; the alternating sequence
    // `D, P, D, P, D, P` rejects that mutant. The child exits on the third
    // poll. The clock is frozen, so the deadline cannot expire between the
    // three polls whatever the scheduling, and the test carries no wall-clock
    // dependency.
    let drains = Cell::new(0_u8);
    let polls = Cell::new(0_u8);
    let events = RefCell::new(Vec::new());
    let mut child = 0_u8;
    let outcome = wait_loop(
        &mut child,
        SHORT,
        Wait {
            drain: |_child: &mut u8| {
                events.borrow_mut().push(b'D');
                drains.set(drains.get() + 1);
                Ok(())
            },
            poll: |_child: &mut u8| {
                events.borrow_mut().push(b'P');
                polls.set(polls.get() + 1);
                Ok((polls.get() >= 3).then(|| exited_status(0)))
            },
            sleep: NO_SLEEP,
            now: frozen_clock(),
        },
    );
    assert!(is_exited(&outcome), "the loop must return Exited");
    assert_eq!(
        drains.get(),
        polls.get(),
        "the drain must run before every poll, so the counts are equal"
    );
    assert_eq!(polls.get(), 3, "the child exited on the third poll");
    assert_eq!(
        events.into_inner(),
        b"DPDPDP".to_vec(),
        "the drain must run before each poll, alternating D and P through the final poll"
    );
}

#[test]
fn a_successful_drain_never_marks_a_failure() {
    let mut was_failing = false;
    record_drain(&mut was_failing, Ok(()));
    assert!(
        !was_failing,
        "a drain that always succeeds must never mark a failure"
    );
}

#[test]
fn drain_emits_exactly_two_warnings_across_err_err_ok_err() {
    // The flag-only view cannot distinguish "warn once per transition" from
    // "warn on every failure": both leave the flag correct. Count the actual
    // WARN events across `Err, Err, Ok, Err`, which must be two (the first
    // failure and the failure after the success); a mutant that dropped the
    // `!*was_failing` guard would emit three.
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// For any sequence of drain results, `record_drain` warns once per
    /// failing run — each `true` that opens the sequence or follows a `false`
    /// — and leaves the flag equal to the last result.
    #[test]
    fn record_drain_warns_once_per_failing_run(
        sequence in prop::collection::vec(any::<bool>(), 0..=64),
    ) {
        let mut expected_warnings = 0_usize;
        let mut previous_failed = false;
        for &failed in &sequence {
            if failed && !previous_failed {
                expected_warnings += 1;
            }
            previous_failed = failed;
        }
        let count = Arc::new(AtomicUsize::new(0));
        let subscriber = WarningCounter(Arc::clone(&count));
        let mut was_failing = false;
        tracing::subscriber::with_default(subscriber, || {
            for &failed in &sequence {
                let result = if failed { failing_drain() } else { Ok(()) };
                record_drain(&mut was_failing, result);
            }
        });
        prop_assert_eq!(
            count.load(Ordering::SeqCst),
            expected_warnings,
            "one warning per failing run"
        );
        prop_assert_eq!(
            was_failing,
            sequence.last().copied().unwrap_or(false),
            "the flag equals whether the last drain failed"
        );
    }

    /// Whatever the drain results, `wait_loop` returns the fake child's
    /// `Exited` outcome once it exits, with the drain running before every
    /// poll.
    #[test]
    fn wait_loop_returns_exited_whatever_the_drain_results(
        results in prop::collection::vec(any::<bool>(), 0..=12),
        exit_at in 0_usize..=8,
    ) {
        let drains = Cell::new(0_usize);
        let polls = Cell::new(0_usize);
        let events = RefCell::new(Vec::new());
        let mut child = 0_u8;
        let outcome = wait_loop(
            &mut child,
            SHORT,
            Wait {
                drain: |_child: &mut u8| {
                    events.borrow_mut().push(b'D');
                    let index = drains.get();
                    drains.set(index + 1);
                    match results.get(index) {
                        Some(true) => failing_drain(),
                        _ => Ok(()),
                    }
                },
                poll: |_child: &mut u8| {
                    events.borrow_mut().push(b'P');
                    let count = polls.get() + 1;
                    polls.set(count);
                    Ok((count > exit_at).then(|| exited_status(0)))
                },
                sleep: NO_SLEEP,
                now: frozen_clock(),
            },
        );
        prop_assert!(is_exited(&outcome), "a finished child must return Exited");
        prop_assert_eq!(
            drains.get(),
            polls.get(),
            "the drain must run before every poll"
        );
        let mut expected = Vec::new();
        for _ in 0..=exit_at {
            expected.extend_from_slice(b"DP");
        }
        prop_assert_eq!(
            events.into_inner(),
            expected,
            "each iteration drains before polling, alternating D and P"
        );
    }
}
