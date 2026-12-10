//! Ownership of the background task used for workspace preparation.

use tokio::task::JoinHandle;

/// A task owned by a language-server instance while workspace work is pending.
#[derive(Default)]
pub(super) struct WorkspaceTask(Option<JoinHandle<()>>);

impl WorkspaceTask {
    /// Return whether an owned task is still retained.
    pub(super) fn has_retained_task(&self) -> bool { self.0.is_some() }

    /// Abort and discard the currently owned task.
    pub(super) fn abort(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }

    /// Replace the owned task, aborting superseded work first.
    pub(super) fn replace(&mut self, task: JoinHandle<()>) {
        self.abort();
        self.0 = Some(task);
    }

    /// Drop the owned task handle after its result has been applied.
    pub(super) fn clear(&mut self) { self.0 = None; }

    /// Take the task so shutdown can cancel and await it.
    pub(super) fn take(&mut self) -> Option<JoinHandle<()>> { self.0.take() }
}
