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
    ///
    /// This is `pub(super)` so only the composition root in `server.rs` can
    /// start a transaction; a handler cannot bypass that method's clearing of
    /// the composition root's workspace state.
    pub(super) fn begin(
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
    ///
    /// Restricted to the composition root so folders cannot be replaced
    /// without starting a full initialization transaction.
    pub(super) fn set_folders(&mut self, folders: Vec<WorkspaceFolder>) { self.folders = folders; }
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

    mod properties {
        //! Property coverage for lifecycle transition invariants.

        use proptest::prelude::*;
        use tokio::runtime::Builder;

        use super::*;
        use crate::lsp::{TextDocumentIdentifier, Url};

        /// Fixed document limit from `DeferredDocumentSaves`.
        const MAX_DEFERRED_DOCUMENTS: usize = 128;

        #[derive(Clone, Debug)]
        enum LifecycleOperation {
            /// Start a new initialization transaction.
            Begin { pending: bool },
            /// Defer one did-save notification.
            DeferSave { uri: u8, source_length: u8 },
            /// Finish the current initialization.
            FinishCurrent,
            /// Finish an identifier that is not current.
            FinishStale,
            /// Install a fresh background task.
            ReplaceTask,
            /// Take the retained task handle.
            TakeTask,
        }

        fn lifecycle_operations() -> impl Strategy<Value = Vec<LifecycleOperation>> {
            let operation = prop_oneof![
                any::<bool>().prop_map(|pending| LifecycleOperation::Begin { pending }),
                (0_u8..8, 0_u8..32).prop_map(|(uri, source_length)| {
                    LifecycleOperation::DeferSave { uri, source_length }
                }),
                Just(LifecycleOperation::FinishCurrent),
                Just(LifecycleOperation::FinishStale),
                Just(LifecycleOperation::ReplaceTask),
                Just(LifecycleOperation::TakeTask),
            ];
            prop::collection::vec(operation, 0..48)
        }

        fn save(uri: u8, source_length: u8) -> DidSaveTextDocumentParams {
            let Ok(uri) = Url::parse(&format!("file:///deferred-{uri}.rs")) else {
                panic!("test URI must parse");
            };
            DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier { uri },
                text: Some("x".repeat(usize::from(source_length))),
            }
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(32))]

            #[test]
            fn preserves_lifecycle_transition_invariants(
                operations in lifecycle_operations()
            ) {
                let runtime = Builder::new_current_thread()
                    .build()
                    .expect("test runtime must build");
                let _guard = runtime.enter();
                let mut lifecycle = WorkspaceLifecycle::default();
                let mut current_id: Option<u64> = None;
                let mut retained_task = false;

                for operation in operations {
                    match operation {
                        LifecycleOperation::Begin { pending } => {
                            let id = lifecycle.begin(Vec::new(), pending);
                            let expected = current_id
                                .map_or(1, |previous| previous.wrapping_add(1));
                            prop_assert_eq!(
                                id,
                                expected,
                                "begin must increment the identifier by one"
                            );
                            current_id = Some(id);
                            retained_task = false;
                            prop_assert_eq!(
                                lifecycle.deferred_count(),
                                0,
                                "begin must clear deferred saves"
                            );
                            prop_assert!(
                                !lifecycle.task.has_retained_task(),
                                "begin must drop the retained task handle"
                            );
                        }
                        LifecycleOperation::DeferSave { uri, source_length } => {
                            let pending_before = lifecycle.preparation_pending();
                            let count_before = lifecycle.deferred_count();
                            if let Ok(depth) =
                                lifecycle.defer_save(save(uri, source_length))
                            {
                                prop_assert_eq!(
                                    depth,
                                    lifecycle.deferred_count(),
                                    "defer_save must report the retained depth"
                                );
                            } else {
                                prop_assert_eq!(
                                    lifecycle.deferred_count(),
                                    count_before,
                                    "a rejected save must not change the queue"
                                );
                                prop_assert_eq!(
                                    lifecycle.preparation_pending(),
                                    pending_before,
                                    "a rejected save must not change the flag"
                                );
                            }
                        }
                        LifecycleOperation::FinishCurrent => {
                            let Some(id) = current_id else { continue };
                            let drained = lifecycle.finish(id);
                            prop_assert!(
                                drained.is_some(),
                                "finishing the current initialization must succeed"
                            );
                            prop_assert_eq!(
                                lifecycle.deferred_count(),
                                0,
                                "finishing must drain deferred saves"
                            );
                            prop_assert!(
                                !lifecycle.preparation_pending(),
                                "finishing must clear the preparation flag"
                            );
                        }
                        LifecycleOperation::FinishStale => {
                            let stale_id = current_id
                                .map_or(1, |id| id.wrapping_add(1));
                            let pending_before = lifecycle.preparation_pending();
                            let count_before = lifecycle.deferred_count();
                            prop_assert!(
                                lifecycle.finish(stale_id).is_none(),
                                "a stale initialization must not finish"
                            );
                            prop_assert_eq!(
                                lifecycle.preparation_pending(),
                                pending_before,
                                "a stale finish must not change the flag"
                            );
                            prop_assert_eq!(
                                lifecycle.deferred_count(),
                                count_before,
                                "a stale finish must not drain deferred saves"
                            );
                        }
                        LifecycleOperation::ReplaceTask => {
                            lifecycle.replace_task(tokio::spawn(pending::<()>()));
                            retained_task = true;
                            prop_assert!(
                                lifecycle.task.has_retained_task(),
                                "replace_task must retain the new handle"
                            );
                        }
                        LifecycleOperation::TakeTask => {
                            let taken = lifecycle.take_task();
                            prop_assert_eq!(
                                taken.is_some(),
                                retained_task,
                                "take_task must report whether a handle was retained"
                            );
                            retained_task = false;
                        }
                    }

                    prop_assert!(
                        lifecycle.deferred_count() <= MAX_DEFERRED_DOCUMENTS,
                        "deferred saves must stay within the fixed document limit"
                    );
                }
            }

            #[test]
            fn begin_wraps_the_initialization_identifier(
                start in (u64::MAX - 8)..=u64::MAX
            ) {
                let mut lifecycle = WorkspaceLifecycle {
                    initialization_id: start,
                    ..WorkspaceLifecycle::default()
                };

                let id = lifecycle.begin(Vec::new(), true);

                prop_assert_eq!(
                    id,
                    start.wrapping_add(1),
                    "begin must wrap the identifier at u64::MAX"
                );
            }
        }
    }
}
