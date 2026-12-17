//! The spawned child, ended as a whole tree through `process-wrap`.
//!
//! `process-wrap` gives a Unix process group and a Windows job object behind a
//! safe API, so ending the tree needs no `unsafe` and no helper process. This
//! module is compiled only with the `nested-cargo-process-tree` feature, which
//! the test crates enable and nested fixtures do not.
//!
//! Spawning and killing use the wrapper; completion uses the leader underneath
//! it. `process-wrap` 10 reports a Windows job-object child as running until
//! every process in the job has exited, while this module must release the
//! caller as soon as the leader exits: a descendant that survives its parent
//! only gets the bounded output drain (`DRAIN_GRACE`), never a longer wait.
//! Asking the leader's own child also avoids a Unix trap where the wrapper
//! reaps the leader before its inner `std::process::Child` can report it.

use std::{
    io,
    process::{ChildStderr, ChildStdout, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(windows)]
use process_wrap::std::JobObject;
#[cfg(unix)]
use process_wrap::std::ProcessGroup;
use process_wrap::std::{ChildWrapper, CommandWrap};

/// How long to wait for the direct child to be reaped after it is killed.
const REAP_BOUND: Duration = Duration::from_secs(5);

/// A child that leads a process group or job object it can be killed through.
pub(super) struct Spawned(Box<dyn ChildWrapper>);

impl Spawned {
    /// Spawn `cmd` with both output pipes, as the leader of its own tree.
    ///
    /// The wrapper takes the [`Command`] by value, so `cmd` is left holding only
    /// its program, arguments and working directory: callers run a command once,
    /// and the environment it was given travels with the spawned copy.
    pub(super) fn spawn(cmd: &mut Command) -> io::Result<Self> {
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
        wrapped.spawn().map(Self)
    }

    /// Take the piped standard output, once.
    pub(super) fn take_stdout(&mut self) -> Option<ChildStdout> { self.0.stdout().take() }

    /// Take the piped standard error, once.
    pub(super) fn take_stderr(&mut self) -> Option<ChildStderr> { self.0.stderr().take() }

    /// Poll the direct child's exit status without blocking, or writing.
    ///
    /// This is a pure query over the leader: it reads the child beneath the
    /// wrapper and never the wrapper's own completion rule. On Windows in
    /// `process-wrap` 10 the job-object wrapper keeps reporting `None` until
    /// the whole job empties; using it here would turn "leader finished, a
    /// descendant lingers" into a timeout. Output collection already bounds
    /// such a descendant. Job-notification bookkeeping is
    /// [`Spawned::drain_job_notifications`], which the polling caller runs
    /// separately.
    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.0.inner_mut().try_wait()
    }

    /// Consume the job-notification queue, reporting any failure.
    ///
    /// Only Windows has the queue: `process-wrap` posts a notification per
    /// process start and exit onto the job's completion port, and polling the
    /// wrapper consumes them so a long build cannot grow the queue without
    /// bound. Unix has a process group and no such port, so this method does
    /// not exist there and neither does its call site in `bounded`.
    ///
    /// This is a command with a side effect, and its error is returned rather
    /// than discarded: the polling caller owns the decision about what a
    /// bookkeeping failure means for the command.
    #[cfg(windows)]
    pub(super) fn drain_job_notifications(&mut self) -> io::Result<()> {
        self.0.try_wait().map(|_status| ())
    }

    /// End the child and its descendants, then reap the direct child within
    /// [`REAP_BOUND`].
    ///
    /// A descendant that survives its parent keeps the build-directory lock and
    /// the pipe write ends. Starting the kill on the wrapped child signals the
    /// whole process group (Unix) or terminates the job object (Windows). If
    /// that fails, the direct child alone is killed, which is what this did
    /// before the tree was wrapped. The reap is polled rather than waited for,
    /// because `ChildWrapper::kill` waits without a deadline and a stalled wait
    /// would defeat the bound the module above exists to provide.
    ///
    /// Limits: a descendant that left the group or the job (a daemon that made
    /// its own session, say) is not reached.
    pub(super) fn terminate(&mut self) {
        if self.0.start_kill().is_err() {
            let _ = self.0.inner_mut().start_kill();
        }
        let deadline = Instant::now() + REAP_BOUND;
        while matches!(self.0.inner_mut().try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if matches!(self.0.inner_mut().try_wait(), Ok(None)) {
            tracing::warn!(
                bound_seconds = REAP_BOUND.as_secs(),
                "nested cargo leader was not reaped within the bound after the tree kill; \
                 a descendant may still hold the output pipes"
            );
        }
    }
}
