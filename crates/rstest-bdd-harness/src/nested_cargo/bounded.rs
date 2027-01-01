//! Bounded execution of a nested `cargo` invocation.
//!
//! Both output pipes are drained concurrently, because a chatty build would
//! otherwise fill a pipe buffer and deadlock the child on a blocking write.
//! The child is killed when the wall-clock bound expires, and the error
//! carries the command context plus the output captured so far.
//!
//! Draining to EOF is the natural terminator and is wrong on the timeout path:
//! killing the direct child does not reap its grandchildren, they inherit the
//! pipe write ends, and a join waits for *them* rather than for the bound.
//! `Collector` therefore caps the post-kill collection at a shared grace
//! deadline instead.

use std::{
    io,
    process::{Command, ExitStatus, Output},
    thread,
    time::{Duration, Instant},
};

use super::{
    capture::{ChildOutcome, ProcessCapture, StreamCapture},
    collector::{Collector, StreamKind},
};

// The spawned child, and how a timeout ends it. With the
// `nested-cargo-process-tree` feature (which the test crates enable) the whole
// tree is ended through `process-wrap`; without it only the direct child is
// killed. The feature is off for everything a nested fixture builds, so the
// fixtures' dependency graphs do not carry `process-wrap` and its platform
// crates into their cold, timed builds.
#[cfg(feature = "nested-cargo-process-tree")]
#[path = "bounded/tree.rs"]
mod spawned;
#[cfg(not(feature = "nested-cargo-process-tree"))]
#[path = "bounded/plain.rs"]
mod spawned;

use spawned::Spawned;

/// Per-invocation wall-clock bound for each nested `cargo` call.
///
/// Realistic warm invocations finish well inside this bound; it exists to
/// turn a hang into a named failure with the captured output attached rather
/// than letting the test runner's own timeout kill the test with a
/// runner-generated message.
pub(super) const CHILD_TIMEOUT: Duration = Duration::from_secs(300);

/// Grace period for collecting output after the child has exited or been
/// killed.
///
/// Output is normally at EOF the moment the child exits, so this only covers
/// descendants that inherited the pipe write ends — `cargo` does not reap a
/// `rustc` it started when it is itself killed. Waiting for those to exit is
/// what let an expired preparation bound run on until the test runner killed
/// the whole test, so the wait is capped instead.
pub(super) const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// Run a child process to completion under the wall-clock bound, draining
/// both output pipes concurrently.
///
/// On timeout the child is killed and the error carries the output captured so
/// far. With the `nested-cargo-process-tree` feature its descendants are killed
/// too (a process group on Unix, a job object on Windows); without it only the
/// direct child is.
///
/// # Errors
///
/// Returns the spawn or wait error when the child cannot be spawned, and a
/// [`std::io::ErrorKind::TimedOut`] error carrying the captured output when
/// the bound is exceeded.
pub fn run_bounded(cmd: &mut Command) -> io::Result<Output> {
    run_bounded_with_timeout(cmd, CHILD_TIMEOUT)
}

/// [`run_bounded`] with an explicit timeout, for callers that size their own
/// bound.
///
/// The returned [`Output`] is a compatibility projection of
/// [`run_bounded_capture`]: its streams are the exact retained prefixes, which
/// may be incomplete if a pipe did not reach EOF before the collection
/// deadline or if a descendant kept a write end open. Use
/// [`run_bounded_capture`] and [`ProcessCapture::stdout`] /
/// [`super::capture::StreamCapture::complete_bytes`] when the bytes must be
/// parsed as a whole stream. Use
/// [`run_bounded_with_timeout_and_output_limit`] when only a bounded
/// diagnostic report is needed.
///
/// # Errors
///
/// As [`run_bounded`].
pub fn run_bounded_with_timeout(cmd: &mut Command, timeout: Duration) -> io::Result<Output> {
    run_bounded_with_timeout_and_output_limit(cmd, timeout, usize::MAX)
}

/// [`run_bounded_with_timeout`] with an explicit per-stream output cap.
///
/// The cap bounds retained output while the child runs; bytes beyond it are
/// read and discarded without killing or signalling the child. The returned
/// [`Output`] never exceeds `output_limit` bytes per stream, including the
/// output attached to a timeout error. The cap is opt-in because a caller that
/// parses the child's output cannot recover a record that was discarded; use
/// [`run_bounded_capture`] to inspect that completeness fact directly.
///
/// # Errors
///
/// As [`run_bounded`].
pub fn run_bounded_with_timeout_and_output_limit(
    cmd: &mut Command,
    timeout: Duration,
    output_limit: usize,
) -> io::Result<Output> {
    let capture = run_bounded_capture(cmd, timeout, output_limit)?;
    capture
        .into_legacy_output()
        .ok_or_else(|| io::Error::other("the bounded capture did not end in a normal child exit"))
}

/// Run a child process under the wall-clock bound and report detailed capture
/// completeness for both streams.
///
/// The child is killed when `timeout` expires and its descendants are ended
/// with it when the `nested-cargo-process-tree` feature is enabled. A normal
/// exit starts one shared collection grace period for both streams; collection
/// stops at that absolute deadline even if an inherited descendant still holds
/// a pipe write end.
///
/// # Errors
///
/// Returns the spawn or wait error when the child cannot be spawned or waited
/// on, and a [`std::io::ErrorKind::TimedOut`] error carrying the retained
/// prefixes and their labels when the bound is exceeded. A wait error also
/// carries both retained prefixes in its message.
pub fn run_bounded_capture(
    cmd: &mut Command,
    timeout: Duration,
    output_limit: usize,
) -> io::Result<ProcessCapture> {
    let mut child = Spawned::spawn(cmd)?;
    let Some(stdout_pipe) = child.take_stdout() else {
        child.terminate();
        return Err(broken_pipe("stdout"));
    };
    let Some(stderr_pipe) = child.take_stderr() else {
        drop(stdout_pipe);
        child.terminate();
        return Err(broken_pipe("stderr"));
    };
    let collector = Collector::spawn(stdout_pipe, stderr_pipe, output_limit);

    match wait_bounded(&mut child, timeout) {
        Outcome::Exited(status) => {
            let (stdout, stderr) = collect_after_stop(&collector);
            Ok(ProcessCapture::new(
                ChildOutcome::Exited(status),
                stdout,
                stderr,
            ))
        }
        Outcome::TimedOut => {
            child.terminate();
            let (stdout, stderr) = collect_after_stop(&collector);
            Err(ProcessCapture::timeout_error_from(timeout, stdout, stderr))
        }
        Outcome::Failed(err) => {
            child.terminate();
            let (stdout, stderr) = collect_after_stop(&collector);
            Err(ProcessCapture::wait_error_from(&err, &stdout, &stderr))
        }
    }
}

/// Freeze both streams at the shared post-termination collection deadline.
///
/// The deadline is measured from now, not from the spawn: the child may have
/// used the whole bound, and output already buffered in the pipes must still
/// be collected. A zero grace would stamp a deadline that has already passed,
/// discarding buffered output and any timely EOF that arrives with it.
fn collect_after_stop(collector: &Collector) -> (StreamCapture, StreamCapture) {
    collector.set_cutoff(Instant::now() + DRAIN_GRACE);
    (
        collector.collect(StreamKind::Stdout),
        collector.collect(StreamKind::Stderr),
    )
}

/// Result of the bounded wait.
enum Outcome {
    /// The child exited with `status`.
    Exited(std::process::ExitStatus),
    /// The wall-clock bound elapsed before the child exited.
    TimedOut,
    /// Waiting on the child failed.
    Failed(io::Error),
}

/// The per-poll hooks of [`wait_loop`], bundled so the loop takes few arguments.
///
/// `drain` runs first (a no-op on builds with no job-notification queue) and
/// its error is folded into the warning state as bookkeeping, never a child
/// outcome. `poll` then reports the child's own status. Both take the child by
/// `&mut` reborrow rather than capturing it, so they never hold two mutable
/// borrows at once. `sleep` paces the polls between iterations, and `now` is
/// the clock the deadline is measured against, injectable so tests can freeze
/// or advance it without depending on wall-clock scheduling.
struct Wait<D, P, N> {
    /// Consumes the job-notification queue before each poll (a no-op elsewhere).
    drain: D,
    /// Reports the child's own exit status, or `None` while it still runs.
    poll: P,
    /// The pause between polls once the child has not exited.
    sleep: Duration,
    /// Reads the clock the deadline is compared against.
    now: N,
}

/// Poll the child until it exits, the deadline passes, or waiting fails.
///
/// Each iteration runs [`Wait::drain`], folds its result into the warning state
/// with [`record_drain`], then asks [`Wait::poll`] for the child's status. The
/// poll result is returned unchanged, so a drain failure can never turn a
/// finished child into `Failed`. `timeout` bounds the wait as measured by
/// [`Wait::now`].
///
/// This is the seam the tests drive with a fake child, exercising the real loop
/// on every platform instead of asserting on a hand-built constant.
fn wait_loop<C, D, P, N>(child: &mut C, timeout: Duration, wait: Wait<D, P, N>) -> Outcome
where
    D: FnMut(&mut C) -> io::Result<()>,
    P: FnMut(&mut C) -> io::Result<Option<ExitStatus>>,
    N: FnMut() -> Instant,
{
    let Wait {
        mut drain,
        mut poll,
        sleep,
        mut now,
    } = wait;
    let deadline = now() + timeout;
    let mut was_failing = false;
    loop {
        record_drain(&mut was_failing, drain(child));
        match poll(child) {
            Ok(Some(status)) => return Outcome::Exited(status),
            Ok(None) => {
                if now() >= deadline {
                    return Outcome::TimedOut;
                }
            }
            Err(err) => return Outcome::Failed(err),
        }
        thread::sleep(sleep);
    }
}

/// Fold one drain result into the warning state, emitting a single warning per
/// failure transition.
///
/// A failing drain is reported once (gated by `was_failing`, so a persistent
/// error does not fill the log at the poll interval) and the next success
/// re-arms the warning. The error is then discarded: the caller polls the child
/// separately, so a drain failure never changes the poll outcome.
fn record_drain(was_failing: &mut bool, drain: io::Result<()>) {
    if let Err(err) = drain {
        if !*was_failing {
            tracing::warn!(
                error = %err,
                "nested cargo could not drain its job notifications; continuing to poll"
            );
            *was_failing = true;
        }
    } else {
        *was_failing = false;
    }
}

/// Poll the child until it exits, the deadline passes, or waiting fails.
///
/// On the Windows tree-kill build each iteration drains the job-notification
/// queue before asking the leader whether it has exited; every other build has
/// no queue, so the drain is a no-op. The loop is [`wait_loop`]; a drain
/// failure is reported once per failure transition and never changes the poll
/// result.
fn wait_bounded(child: &mut Spawned, timeout: Duration) -> Outcome {
    #[cfg(all(windows, feature = "nested-cargo-process-tree"))]
    let drain = |child: &mut Spawned| child.drain_job_notifications();
    #[cfg(not(all(windows, feature = "nested-cargo-process-tree")))]
    let drain = |_child: &mut Spawned| Ok(());
    wait_loop(
        child,
        timeout,
        Wait {
            drain,
            poll: Spawned::try_wait,
            sleep: Duration::from_millis(50),
            now: Instant::now,
        },
    )
}

/// Error for a missing piped stream; `run_bounded` always pipes both.
fn broken_pipe(stream: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::UnexpectedEof,
        format!("nested cargo did not provide a piped {stream}; run_bounded always pipes"),
    )
}

#[cfg(test)]
#[path = "bounded/drain_tests.rs"]
mod drain_tests;

#[cfg(test)]
#[path = "bounded/tests.rs"]
mod tests;
