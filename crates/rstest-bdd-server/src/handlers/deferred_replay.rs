//! Background indexing for did-save notifications held during preparation.
//!
//! The worker performs filesystem reads and parsing off the current-thread LSP
//! executor. Its event returns completed indexes to the router, where state
//! mutation and diagnostic publication remain serialized.

use std::path::PathBuf;

use async_lsp::ClientSocket;
use tracing::{Instrument, debug, info_span, warn};

use super::{
    diagnostics::{FeatureDiagnosticPublication, publish_all_feature_diagnostics},
    text_document::{
        apply_feature_index_result,
        apply_rust_source_index_result,
        index_saved_document,
    },
    util::has_extension,
    workspace_metrics::{record_deferred_save_depth, record_workspace_outcome},
};
use crate::{
    indexing::{
        FeatureFileIndex,
        FeatureIndexError,
        RustSourceIndexResult,
        RustStepIndexError,
        WorkspaceRoot,
        index_feature_source_owned,
        index_rust_file_with_bindings,
        index_rust_source_owned_with_bindings,
    },
    lsp::DidSaveTextDocumentParams,
    server::ServerState,
};

/// Completed indexes from a deferred did-save replay worker.
pub struct DeferredDocumentSavesIndexed {
    /// Identifier of the workspace initialization that produced these indexes.
    initialization_id: u64,
    /// Index results produced by the background replay.
    results: Vec<DeferredDocumentSaveIndex>,
}

/// An index result produced while replaying one deferred document save.
enum DeferredDocumentSaveIndex {
    /// A feature-file indexing result ready for router-owned application.
    Feature {
        /// Path of the indexed feature file.
        path: PathBuf,
        /// Result of indexing the feature file.
        result: Result<FeatureFileIndex, FeatureIndexError>,
    },
    /// A Rust-file indexing result ready for router-owned application.
    Rust {
        /// Path of the indexed Rust file.
        path: PathBuf,
        /// Result of indexing the Rust file.
        result: Result<RustSourceIndexResult, RustStepIndexError>,
    },
}

/// Start a bounded deferred-save replay without blocking the router.
pub(crate) fn start_deferred_document_save_replay(
    state: &mut ServerState,
    initialization_id: u64,
    deferred_document_saves: Vec<DidSaveTextDocumentParams>,
) {
    record_deferred_save_depth(0);
    let Some(client) = state.client().cloned() else {
        for params in deferred_document_saves {
            record_workspace_outcome("deferred-save", "replayed");
            index_saved_document(state, params);
        }
        return;
    };
    let workspace_root = state.workspace_root_for_replay();
    let span = info_span!("deferred_save_replay", initialization_id);
    let task = tokio::spawn(
        async move {
            let results = tokio::task::spawn_blocking(move || {
                index_deferred_document_saves(deferred_document_saves, workspace_root.as_ref())
            })
            .await;
            match results {
                Ok(results) => emit_replayed_indexes(&client, initialization_id, results),
                Err(error) => {
                    record_workspace_outcome("deferred-save", "join-failure");
                    warn!(error = %error, "deferred document-save replay task failed");
                }
            }
        }
        .instrument(span),
    );
    state.workspace_lifecycle_mut().replace_task(task);
}

/// Emit completed deferred indexes back to the LSP router.
fn emit_replayed_indexes(
    client: &ClientSocket,
    initialization_id: u64,
    results: Vec<DeferredDocumentSaveIndex>,
) {
    if let Err(error) = client.emit(DeferredDocumentSavesIndexed {
        initialization_id,
        results,
    }) {
        record_workspace_outcome("deferred-save", "event-delivery-failure");
        warn!(error = %error, event = "deferred-save-indexed", "failed to publish deferred indexes");
    }
}

/// Apply background deferred-save indexing results on the router task.
pub fn handle_deferred_document_saves_indexed(
    state: &mut ServerState,
    event: DeferredDocumentSavesIndexed,
) {
    if !state
        .workspace_lifecycle()
        .is_current(event.initialization_id)
    {
        debug!(
            initialization_id = event.initialization_id,
            "discarding stale deferred-save replay"
        );
        return;
    }
    state.workspace_lifecycle_mut().clear_task();
    for result in event.results {
        record_workspace_outcome("deferred-save", "replayed");
        match result {
            DeferredDocumentSaveIndex::Feature { path, result } => {
                apply_feature_index_result(
                    state,
                    &path,
                    result,
                    FeatureDiagnosticPublication::DeferredReplay,
                );
            }
            DeferredDocumentSaveIndex::Rust { path, result } => {
                apply_rust_source_index_result(
                    state,
                    &path,
                    result,
                    FeatureDiagnosticPublication::DeferredReplay,
                );
            }
        }
    }
    publish_all_feature_diagnostics(state);
}

/// Index every deferred document that has a supported file extension.
fn index_deferred_document_saves(
    deferred_document_saves: Vec<DidSaveTextDocumentParams>,
    workspace_root: Option<&WorkspaceRoot>,
) -> Vec<DeferredDocumentSaveIndex> {
    deferred_document_saves
        .into_iter()
        .filter_map(|params| index_deferred_document_save(params, workspace_root))
        .collect()
}

/// Index one deferred document, returning no result for unsupported paths.
fn index_deferred_document_save(
    params: DidSaveTextDocumentParams,
    workspace_root: Option<&WorkspaceRoot>,
) -> Option<DeferredDocumentSaveIndex> {
    let DidSaveTextDocumentParams {
        text_document,
        text,
    } = params;
    let path = text_document.uri.to_file_path().ok()?;
    if has_extension(&path, "feature") {
        let result = text.map_or_else(
            || index_disk_backed_feature(&path, workspace_root),
            |source| index_feature_source_owned(path.clone(), source),
        );
        Some(DeferredDocumentSaveIndex::Feature { path, result })
    } else if has_extension(&path, "rs") {
        let result = text.map_or_else(
            || index_rust_file_with_bindings(&path),
            |source| index_rust_source_owned_with_bindings(path.clone(), source),
        );
        Some(DeferredDocumentSaveIndex::Rust { path, result })
    } else {
        None
    }
}

/// Read and index a feature file through the workspace capability.
fn index_disk_backed_feature(
    path: &std::path::Path,
    workspace_root: Option<&WorkspaceRoot>,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    let workspace_root = workspace_root.ok_or(FeatureIndexError::WorkspaceRootUnavailable)?;
    workspace_root.index_feature_file(path)
}

#[cfg(test)]
mod tests {
    //! Tests for background deferred-save replay results.

    use std::{future::pending, path::Path};

    use async_lsp::ClientSocket;
    use metrics::with_local_recorder;
    use tokio::sync::oneshot;

    use super::*;
    use crate::{
        config::ServerConfig,
        handlers::workspace_metrics::WorkspaceRecorder,
        indexing::index_feature_source,
    };

    struct CancellationSignal(Option<oneshot::Sender<()>>);

    impl Drop for CancellationSignal {
        fn drop(&mut self) {
            if let Some(sender) = self.0.take() {
                let _ = sender.send(());
            }
        }
    }

    #[test]
    fn deferred_replay_delivery_failure_records_a_bounded_outcome() {
        let recorder = WorkspaceRecorder::default();

        with_local_recorder(&recorder, || {
            emit_replayed_indexes(&ClientSocket::new_closed(), 1, Vec::new());
        });

        assert_eq!(
            recorder.workspace_outcome_count("deferred-save", "event-delivery-failure"),
            1
        );
    }

    /// Channels and handle for the spawned workspace task under test.
    struct StaleReplayTask {
        /// Signals that the task has started.
        started: oneshot::Receiver<()>,
        /// Requests a liveness acknowledgement from the task.
        liveness_sender: oneshot::Sender<()>,
        /// Receives the liveness acknowledgement.
        ack: oneshot::Receiver<()>,
        /// Resolves when the task is dropped.
        cancelled: oneshot::Receiver<()>,
        /// The spawned task's handle.
        handle: tokio::task::JoinHandle<()>,
    }

    /// Spawn a workspace task that answers one liveness ping before parking.
    fn spawn_stale_replay_task() -> StaleReplayTask {
        let (started_sender, started) = oneshot::channel();
        let (liveness_sender, liveness) = oneshot::channel::<()>();
        let (ack_sender, ack) = oneshot::channel::<()>();
        let (cancelled_sender, cancelled) = oneshot::channel();
        let handle = tokio::spawn(async move {
            let _guard = CancellationSignal(Some(cancelled_sender));
            if started_sender.send(()).is_err() {
                return;
            }
            if liveness.await.is_err() {
                return;
            }
            if ack_sender.send(()).is_err() {
                return;
            }
            pending::<()>().await;
        });
        StaleReplayTask {
            started,
            liveness_sender,
            ack,
            cancelled,
            handle,
        }
    }

    /// Apply a stale deferred-save replay result to `state`.
    fn apply_stale_replay(state: &mut ServerState, stale_id: u64, path: &Path) {
        let index = index_feature_source(path.to_path_buf(), "Feature: stale\n")
            .expect("feature source should index");

        handle_deferred_document_saves_indexed(
            state,
            DeferredDocumentSavesIndexed {
                initialization_id: stale_id,
                results: vec![DeferredDocumentSaveIndex::Feature {
                    path: path.to_path_buf(),
                    result: Ok(index),
                }],
            },
        );
    }

    /// Prove the retained task is aborted by the retry within a fixed bound.
    async fn assert_retry_aborts_retained_task(
        state: &mut ServerState,
        cancelled: oneshot::Receiver<()>,
    ) {
        let retained = state.workspace_lifecycle_mut().take_task();
        assert!(
            retained.is_some(),
            "the stale replay must retain the current workspace task"
        );
        state
            .workspace_lifecycle_mut()
            .replace_task(retained.expect("the retained task handle was just checked"));

        state.begin_workspace_initialization(Vec::new(), true);

        let (cutoff_signal, watchdog) = oneshot::channel::<()>();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(5));
            let _ = cutoff_signal.send(());
        });
        tokio::select! {
            result = cancelled => {
                assert!(
                    result.is_ok(),
                    "a retry must abort the task retained across the stale replay"
                );
            }
            _ = watchdog => {
                panic!("the retry did not abort the retained task within five seconds");
            }
        }
    }

    #[tokio::test]
    async fn stale_replay_does_not_replace_the_current_workspace_task() {
        let mut state = ServerState::new(ServerConfig::default());
        let stale_initialization_id = state.begin_workspace_initialization(Vec::new(), true);
        let current_initialization_id = state.begin_workspace_initialization(Vec::new(), true);
        let task = spawn_stale_replay_task();
        state.workspace_lifecycle_mut().replace_task(task.handle);
        assert!(
            task.started.await.is_ok(),
            "the workspace task should start before the stale replay"
        );
        let path = PathBuf::from("stale.feature");

        apply_stale_replay(&mut state, stale_initialization_id, &path);

        assert!(
            state
                .workspace_lifecycle()
                .is_current(current_initialization_id),
            "the stale replay must preserve the current initialization identifier"
        );
        assert!(
            state.feature_index(&path).is_none(),
            "the stale replay must not install the stale feature index"
        );

        task.liveness_sender
            .send(())
            .expect("the current task should still await its liveness ping");
        assert!(
            task.ack.await.is_ok(),
            "the stale replay must leave the current task running"
        );

        assert_retry_aborts_retained_task(&mut state, task.cancelled).await;
    }
}
