//! In-flight workspace lifecycle state owned by one language-server instance.
//!
//! [`WorkspaceLifecycle`] is a sub-struct of [`super::ServerState`].
//! It groups the workspace folders, the initialization identifier, the
//! preparation flag, the owned background task, and the bounded deferred-save
//! queue so the composition root does not flatten every lifecycle concern onto
//! its own public surface.

use std::fmt;

use tokio::task::JoinHandle;

use super::{
    deferred_saves::{DeferredDocumentSaves, DeferredSaveDropReason},
    workspace_task::WorkspaceTask,
};
use crate::lsp::{DidSaveTextDocumentParams, WorkspaceFolder};

/// Workspace-lifecycle state that is in flight for one server instance.
///
/// The type is exposed publicly only so the binary target, which is a
/// separate crate, can replace and take the owned task handle through
/// [`super::ServerState::workspace_lifecycle_mut`]. It is not part of the
/// library's supported API and must not be re-exported.
#[derive(Default)]
pub struct WorkspaceLifecycle {
    /// Workspace folders from the client.
    folders: Vec<WorkspaceFolder>,
    /// Monotonic identifier for the workspace initialization in progress.
    initialization_id: u64,
    /// Whether a workspace capability is still being prepared.
    preparation_pending: bool,
    /// Background preparation or replay task owned by this server instance.
    task: WorkspaceTask,
    /// Saves received before the workspace capability became available.
    deferred_saves: DeferredDocumentSaves,
}

impl WorkspaceLifecycle {
    /// Start a workspace initialization transaction for `folders`.
    ///
    /// Clearing retained lifecycle state prevents a cancelled initialization
    /// from leaking its folders or capability into a later retry. The
    /// composition root remains responsible for clearing `workspace_info` and
    /// `workspace_root` because those values belong to [`super::ServerState`].
    pub(crate) fn begin(
        &mut self,
        folders: Vec<WorkspaceFolder>,
        preparation_pending: bool,
    ) -> u64 {
        self.task.abort();
        self.initialization_id = self.initialization_id.wrapping_add(1);
        self.set_folders(folders);
        self.preparation_pending = preparation_pending;
        self.deferred_saves.clear();
        self.initialization_id
    }

    /// Return whether `initialization_id` may install workspace state.
    #[must_use]
    pub(crate) fn is_current(&self, initialization_id: u64) -> bool {
        self.initialization_id == initialization_id
    }

    /// Return whether did-save work must wait for the workspace capability.
    #[must_use]
    pub(crate) fn preparation_pending(&self) -> bool { self.preparation_pending }

    /// Finish the current workspace preparation and return deferred saves.
    pub(crate) fn finish(
        &mut self,
        initialization_id: u64,
    ) -> Option<Vec<DidSaveTextDocumentParams>> {
        if !self.is_current(initialization_id) {
            return None;
        }
        self.preparation_pending = false;
        Some(self.deferred_saves.take())
    }

    /// Retain a did-save notification until workspace preparation completes.
    pub(crate) fn defer_save(
        &mut self,
        params: DidSaveTextDocumentParams,
    ) -> Result<usize, DeferredSaveDropReason> {
        self.deferred_saves.push(params)
    }

    /// Return the number of did-save notifications awaiting workspace readiness.
    #[must_use]
    pub(crate) fn deferred_count(&self) -> usize { self.deferred_saves.len() }

    /// Replace the owned task, aborting superseded work first.
    pub fn replace_task(&mut self, task: JoinHandle<()>) { self.task.replace(task); }

    /// Drop the owned task handle after its result has been applied.
    pub(crate) fn clear_task(&mut self) { self.task.clear(); }

    /// Take the task so shutdown can cancel and await it.
    pub fn take_task(&mut self) -> Option<JoinHandle<()>> { self.task.take() }

    /// Access the workspace folders provided by the client.
    #[must_use]
    pub fn folders(&self) -> &[WorkspaceFolder] { &self.folders }

    /// Store workspace folders provided by the client.
    pub(crate) fn set_folders(&mut self, folders: Vec<WorkspaceFolder>) { self.folders = folders; }
}

impl fmt::Debug for WorkspaceLifecycle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorkspaceLifecycle")
            .field("folders", &self.folders)
            .field("initialization_id", &self.initialization_id)
            .field("preparation_pending", &self.preparation_pending)
            .field("task", &self.task.has_retained_task())
            .field("deferred_saves", &self.deferred_saves.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    //! Tests for workspace lifecycle task ownership.

    use std::future::pending;

    use tokio::sync::oneshot;

    use super::*;

    struct CancellationSignal(Option<oneshot::Sender<()>>);

    impl Drop for CancellationSignal {
        fn drop(&mut self) {
            if let Some(sender) = self.0.take() {
                let _ = sender.send(());
            }
        }
    }

    #[tokio::test]
    async fn retry_aborts_the_superseded_workspace_task() {
        let (cancelled_sender, cancelled) = oneshot::channel();
        let (started_sender, started) = oneshot::channel();
        let task = tokio::spawn(async move {
            let _signal = CancellationSignal(Some(cancelled_sender));
            if started_sender.send(()).is_err() {
                return;
            }
            pending::<()>().await;
        });
        let mut lifecycle = WorkspaceLifecycle::default();
        lifecycle.replace_task(task);
        assert!(started.await.is_ok(), "workspace task should start");

        lifecycle.begin(Vec::new(), true);

        assert!(
            cancelled.await.is_ok(),
            "retry should cancel workspace work"
        );
    }
}
