//! The spawned child, ended by killing the direct child only.
//!
//! This is what a build without the `nested-cargo-process-tree` feature gets:
//! no `process-wrap`, so nothing a nested fixture compiles pulls it in. A
//! descendant of a timed-out child can outlive it; output collection stays
//! bounded regardless. The test crates enable the feature for the tree kill.

use std::{
    io,
    process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

/// How long to wait for the direct child to be reaped after it is killed.
const REAP_BOUND: Duration = Duration::from_secs(5);

/// A directly spawned child.
pub(super) struct Spawned(Child);

impl Spawned {
    /// Spawn `cmd` with both output pipes.
    pub(super) fn spawn(cmd: &mut Command) -> io::Result<Self> {
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map(Self)
    }

    /// Take the piped standard output, once.
    pub(super) fn take_stdout(&mut self) -> Option<ChildStdout> { self.0.stdout.take() }

    /// Take the piped standard error, once.
    pub(super) fn take_stderr(&mut self) -> Option<ChildStderr> { self.0.stderr.take() }

    /// Poll the child without blocking.
    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> { self.0.try_wait() }

    /// Nothing to drain without the tree feature; a plain child has no job.
    pub(super) fn drain_job_notifications(&mut self) -> io::Result<()> { Ok(()) }

    /// Kill the direct child and reap it within a bound.
    ///
    /// The reap is polled, not waited for, so a child that does not exit cannot
    /// stall the caller before output collection starts.
    pub(super) fn terminate(&mut self) {
        let _ = self.0.kill();
        let deadline = Instant::now() + REAP_BOUND;
        while matches!(self.0.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
    }
}
