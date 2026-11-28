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
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(windows)]
use process_wrap::std::JobObject;
#[cfg(unix)]
use process_wrap::std::ProcessGroup;
use process_wrap::std::{ChildWrapper, CommandWrap};

use super::drain::Drain;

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
/// On timeout the child and its descendants are killed and the error carries
/// the output captured so far.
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
/// # Errors
///
/// As [`run_bounded`].
pub fn run_bounded_with_timeout(cmd: &mut Command, timeout: Duration) -> io::Result<Output> {
    let mut child = spawn_in_its_own_tree(cmd)?;
    let Some(stdout_pipe) = child.stdout().take() else {
        return Err(broken_pipe("stdout"));
    };
    let Some(stderr_pipe) = child.stderr().take() else {
        return Err(broken_pipe("stderr"));
    };
    let mut stdout = Drain::spawn(stdout_pipe);
    let mut stderr = Drain::spawn(stderr_pipe);

    match wait_bounded(child.as_mut(), timeout) {
        Outcome::Exited(status) => Ok(Output {
            status,
            // Measured from the exit, not from the spawn: the child may have
            // used the whole bound, and its output is already buffered in the
            // drainers by then.
            stdout: stdout.collect_until(Instant::now() + DRAIN_GRACE),
            stderr: stderr.collect_until(Instant::now() + DRAIN_GRACE),
        }),
        Outcome::TimedOut => {
            terminate_tree(child.as_mut());
            Err(timeout_error(
                timeout,
                &stdout.collect_until(Instant::now() + DRAIN_GRACE),
                &stderr.collect_until(Instant::now() + DRAIN_GRACE),
            ))
        }
        Outcome::Failed(err) => {
            terminate_tree(child.as_mut());
            let _ = stdout.collect_until(Instant::now() + DRAIN_GRACE);
            let _ = stderr.collect_until(Instant::now() + DRAIN_GRACE);
            Err(err)
        }
    }
}

/// Spawn `cmd` with both output pipes, as the leader of a tree it can be killed
/// through.
///
/// `process-wrap` gives a Unix process group and a Windows job object behind a
/// safe API, so ending the tree needs no `unsafe` and no helper process. The
/// wrapper takes the [`Command`] by value, so `cmd` is left holding only its
/// program, arguments and working directory: callers run a command once, and
/// the environment it was given travels with the spawned copy.
fn spawn_in_its_own_tree(cmd: &mut Command) -> io::Result<Box<dyn ChildWrapper>> {
    let mut placeholder = Command::new(cmd.get_program());
    placeholder.args(cmd.get_args());
    if let Some(directory) = cmd.get_current_dir() {
        placeholder.current_dir(directory);
    }
    let mut wrapped = CommandWrap::from(std::mem::replace(cmd, placeholder));
    wrapped
        .command_mut()
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    wrapped.wrap(ProcessGroup::leader());
    #[cfg(windows)]
    wrapped.wrap(JobObject);
    wrapped.spawn()
}

/// How long to wait for the direct child to be reaped after it is killed.
const REAP_BOUND: Duration = Duration::from_secs(5);

/// End the child and its descendants, then reap the direct child within
/// [`REAP_BOUND`].
///
/// A descendant that survives its parent keeps the build-directory lock and the
/// pipe write ends. Starting the kill on the wrapped child signals the whole
/// process group (Unix) or terminates the job object (Windows). If that fails,
/// the direct child alone is killed, which is what this did before the tree was
/// wrapped. The reap is polled rather than waited for, because
/// `ChildWrapper::kill` waits without a deadline and a stalled wait would
/// defeat the bound this module exists to provide.
///
/// Limits: a descendant that left the group or the job (a daemon that made its
/// own session, say) is not reached. Neither that, nor a failed kill, nor a
/// child that outlives [`REAP_BOUND`], stops output collection staying bounded
/// by [`DRAIN_GRACE`].
fn terminate_tree(child: &mut dyn ChildWrapper) {
    if child.start_kill().is_err() {
        let _ = child.inner_mut().start_kill();
    }
    let deadline = Instant::now() + REAP_BOUND;
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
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

/// Poll the child until it exits, the deadline passes, or waiting fails.
fn wait_bounded(child: &mut dyn ChildWrapper, timeout: Duration) -> Outcome {
    let deadline = Instant::now() + timeout;
    loop {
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
