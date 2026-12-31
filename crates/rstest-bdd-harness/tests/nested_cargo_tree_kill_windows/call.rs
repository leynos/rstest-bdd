//! Independent outer bounds for the Windows tree-kill tests.
//!
//! Each outer test drives `run_bounded_with_timeout` (the runner under test)
//! and a fixture observer alongside it. Both run on worker threads so the test
//! owns its own deadline: if the runner under test hangs, a plain synchronous
//! call would leave the test's later assertions unreachable until the test
//! runner's own watchdog fired. Instead the test waits on a channel with an
//! explicit bound and reports the hang itself.

use std::{
    io,
    process::{Command, Output},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::Duration,
};

use rstest_bdd_harness::nested_cargo::run_bounded_with_timeout;

/// A bounded call running on its own worker thread.
pub(super) struct CallHandle(Receiver<io::Result<Output>>);

/// Run `command` under `timeout` on a worker thread.
pub(super) fn spawn_bounded_call(command: Command, timeout: Duration) -> CallHandle {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut command = command;
        let _ = sender.send(run_bounded_with_timeout(&mut command, timeout));
    });
    CallHandle(receiver)
}

impl CallHandle {
    /// Wait for the call's result, reporting a timeout or a dead worker.
    ///
    /// The outer error is the test's own deadline; the inner result is the
    /// runner's outcome, returned unchanged.
    pub(super) fn wait(self, bound: Duration, what: &str) -> io::Result<io::Result<Output>> {
        receive(&self.0, bound, what)
    }
}

/// A one-shot observation running on its own worker thread.
pub(super) struct ObserverHandle<T>(Receiver<io::Result<T>>);

/// Run `observe` on a worker thread.
pub(super) fn spawn_observer<T: Send + 'static>(
    observe: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> ObserverHandle<T> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(observe());
    });
    ObserverHandle(receiver)
}

impl<T> ObserverHandle<T> {
    /// Wait for the observation's result, reporting a timeout or a dead worker.
    pub(super) fn wait(self, bound: Duration, what: &str) -> io::Result<io::Result<T>> {
        receive(&self.0, bound, what)
    }
}

/// Receive one result within `bound`, reporting a timeout or a dead sender.
fn receive<T>(
    receiver: &Receiver<io::Result<T>>,
    bound: Duration,
    what: &str,
) -> io::Result<io::Result<T>> {
    receiver.recv_timeout(bound).map_err(|error| match error {
        RecvTimeoutError::Timeout => io::Error::other(format!(
            "{what} did not finish within the independent outer bound of {bound:?}"
        )),
        RecvTimeoutError::Disconnected => {
            io::Error::other(format!("{what} ended without a result"))
        }
    })
}
