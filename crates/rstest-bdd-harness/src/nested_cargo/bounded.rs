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
//! `Drain::collect_until` therefore caps the post-kill collection instead.

use std::{
    io,
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

use super::drain::Drain;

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
/// Capture is not capped, so callers that parse the child's structured output
/// still see the whole stream. Use
/// [`run_bounded_with_timeout_and_output_limit`] when the output is only
/// reported and the caller wants a memory bound instead.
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
/// read and discarded. The returned [`Output`] never exceeds `output_limit`
/// bytes per stream, including the output attached to a timeout error. The cap
/// is opt-in because a caller that parses the child's output cannot recover a
/// record that was discarded.
///
/// # Errors
///
/// As [`run_bounded`].
pub fn run_bounded_with_timeout_and_output_limit(
    cmd: &mut Command,
    timeout: Duration,
    output_limit: usize,
) -> io::Result<Output> {
    let mut child = Spawned::spawn(cmd)?;
    let Some(stdout_pipe) = child.take_stdout() else {
        return Err(broken_pipe("stdout"));
    };
    let Some(stderr_pipe) = child.take_stderr() else {
        return Err(broken_pipe("stderr"));
    };
    let mut stdout = Drain::spawn_with_limit(stdout_pipe, output_limit);
    let mut stderr = Drain::spawn_with_limit(stderr_pipe, output_limit);

    match wait_bounded(&mut child, timeout) {
        Outcome::Exited(status) => Ok(Output {
            status,
            // Measured from the exit, not from the spawn: the child may have
            // used the whole bound, and its output is already buffered in the
            // drainers by then.
            stdout: stdout.collect_until(Instant::now() + DRAIN_GRACE),
            stderr: stderr.collect_until(Instant::now() + DRAIN_GRACE),
        }),
        Outcome::TimedOut => {
            child.terminate();
            Err(timeout_error(
                timeout,
                &stdout.collect_until(Instant::now() + DRAIN_GRACE),
                &stderr.collect_until(Instant::now() + DRAIN_GRACE),
            ))
        }
        Outcome::Failed(err) => {
            child.terminate();
            let _ = stdout.collect_until(Instant::now() + DRAIN_GRACE);
            let _ = stderr.collect_until(Instant::now() + DRAIN_GRACE);
            Err(err)
        }
    }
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

/// Drain the Windows job-notification queue, reporting only a warning.
///
/// Bookkeeping that cannot be kept up to date is not a child failure: ending a
/// healthy build over a notification-port hiccup would be worse than a bounded
/// queue, so the error is logged and the wait continues. The drain exists only
/// on the tree-kill `Spawned`, which is feature-gated, so this whole unit is
/// absent from a Windows build without the feature; that build uses
/// `plain::Spawned`, which has no job object.
#[cfg(all(windows, feature = "nested-cargo-process-tree"))]
fn drain_notifications_logging_failure(child: &mut Spawned) {
    if let Err(err) = child.drain_job_notifications() {
        tracing::warn!(
            error = %err,
            "nested cargo could not drain its job notifications; continuing to poll"
        );
    }
}

/// No queue exists without Windows jobs; the loop's call is compiled out.
#[cfg(not(all(windows, feature = "nested-cargo-process-tree")))]
fn drain_notifications_logging_failure(_child: &mut Spawned) {}

/// Poll the child until it exits, the deadline passes, or waiting fails.
///
/// Each iteration drains the platform's job-notification queue before asking
/// the leader whether it has exited. A drain failure is reported as a warning
/// and the wait continues; see [`drain_notifications_logging_failure`].
fn wait_bounded(child: &mut Spawned, timeout: Duration) -> Outcome {
    let deadline = Instant::now() + timeout;
    loop {
        drain_notifications_logging_failure(child);
        match child.try_wait() {
            Ok(Some(status)) => return Outcome::Exited(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    return Outcome::TimedOut;
                }
            }
            Err(err) => return Outcome::Failed(err),
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Error for a missing piped stream; `run_bounded` always pipes both.
fn broken_pipe(stream: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::UnexpectedEof,
        format!("nested cargo did not provide a piped {stream}; run_bounded always pipes"),
    )
}

/// Build the timeout error with the command context and captured output.
fn timeout_error(timeout: Duration, stdout: &[u8], stderr: &[u8]) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!(
            concat!(
                "nested cargo exceeded its {} s wall-clock bound; the child was killed;\n",
                "stdout so far:\n{}\nstderr so far:\n{}"
            ),
            timeout.as_secs(),
            String::from_utf8_lossy(stdout),
            String::from_utf8_lossy(stderr)
        ),
    )
}
