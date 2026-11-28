//! The spawned child, ended by killing the direct child only.
//!
//! This is what a build without the `nested-cargo-process-tree` feature gets:
//! no `process-wrap`, so nothing a nested fixture compiles pulls it in. A
//! descendant of a timed-out child can outlive it; output collection stays
//! bounded regardless. The test crates enable the feature for the tree kill.

use std::{
    io,
    process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio},
};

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

    /// Kill and reap the direct child.
    pub(super) fn terminate(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
