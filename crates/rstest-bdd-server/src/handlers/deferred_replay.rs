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
        index_feature_source,
        index_feature_source_owned,
        index_rust_file_with_bindings,
        index_rust_source_with_bindings,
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
    let path = params.text_document.uri.to_file_path().ok()?;
    if has_extension(&path, "feature") {
        let result = params.text.map_or_else(
            || index_disk_backed_feature(&path, workspace_root),
            |source| index_feature_source(path.clone(), &source),
        );
        Some(DeferredDocumentSaveIndex::Feature { path, result })
    } else if has_extension(&path, "rs") {
        let result = params.text.map_or_else(
            || index_rust_file_with_bindings(&path),
            |source| index_rust_source_with_bindings(path.clone(), &source),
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
    let source = workspace_root.read_feature_source(path)?;
    index_feature_source_owned(path.to_path_buf(), source)
}

#[cfg(test)]
mod tests {
    //! Tests for background deferred-save replay results.

    use std::{
        future::pending,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };

    use async_lsp::ClientSocket;
    use metrics::with_local_recorder;
    use tokio::sync::oneshot;

    use super::*;
    use crate::{config::ServerConfig, handlers::workspace_metrics::WorkspaceRecorder};

    /// Observes whether the spawned workspace task is dropped.
    #[derive(Default)]
    struct TaskProbe {
        dropped: AtomicBool,
    }

    impl TaskProbe {
        fn mark_dropped(&self) { self.dropped.store(true, Ordering::SeqCst); }

        fn was_dropped(&self) -> bool { self.dropped.load(Ordering::SeqCst) }
    }

    struct ProbeGuard {
        probe: Arc<TaskProbe>,
        cancelled: Option<oneshot::Sender<()>>,
    }

    impl Drop for ProbeGuard {
        fn drop(&mut self) {
            self.probe.mark_dropped();
            if let Some(sender) = self.cancelled.take() {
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

    #[tokio::test]
    async fn stale_replay_does_not_replace_the_current_workspace_task() {
        let mut state = ServerState::new(ServerConfig::default());
        let stale_initialization_id = state.begin_workspace_initialization(Vec::new(), true);
        let current_initialization_id = state.begin_workspace_initialization(Vec::new(), true);
        let probe = Arc::new(TaskProbe::default());
        let task_probe = Arc::clone(&probe);
        let (cancelled_sender, cancelled) = oneshot::channel();
        let (started_sender, started) = oneshot::channel();
        let task = tokio::spawn(async move {
            let _guard = ProbeGuard {
                probe: task_probe,
                cancelled: Some(cancelled_sender),
            };
            if started_sender.send(()).is_err() {
                return;
            }
            pending::<()>().await;
        });
        state.workspace_lifecycle_mut().replace_task(task);
        assert!(
            started.await.is_ok(),
            "the workspace task should start before the stale replay"
        );
        let path = PathBuf::from("stale.feature");
        let index = index_feature_source(path.clone(), "Feature: stale\n")
            .expect("feature source should index");

        handle_deferred_document_saves_indexed(
            &mut state,
            DeferredDocumentSavesIndexed {
                initialization_id: stale_initialization_id,
                results: vec![DeferredDocumentSaveIndex::Feature {
                    path: path.clone(),
                    result: Ok(index),
                }],
            },
        );

        assert!(
            state
                .workspace_lifecycle()
                .is_current(current_initialization_id)
        );
        assert!(state.feature_index(&path).is_none());

        tokio::task::yield_now().await;
        assert!(
            !probe.was_dropped(),
            "the stale replay must not abort the current workspace task"
        );

        state.begin_workspace_initialization(Vec::new(), true);

        assert!(
            cancelled.await.is_ok(),
            "a retry must abort the task retained across the stale replay"
        );
        assert!(
            probe.was_dropped(),
            "the aborted task must be dropped by the retry"
        );
    }
}
