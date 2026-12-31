//! Text document notification handlers update shared state before publishing diagnostics via LSP.
#[cfg(test)]
use rstest_bdd_patterns::MutexExt;
use tracing::{debug, warn};

use crate::lsp::DidSaveTextDocumentParams;

pub(in crate::handlers) mod indexing_metrics;
mod rust_index_result;

use indexing_metrics::{feature_indexing_outcome, record_indexing_outcome};
use rust_index_result::apply_rust_index_result;

use super::{
    diagnostics::{
        FeatureDiagnosticPublication,
        clear_feature_index_diagnostics,
        publish_feature_diagnostics,
    },
    save_pipeline::{IndexOutcomeMapping, SavePipeline, apply_index_result},
    util::has_extension,
    workspace_metrics::{record_deferred_save_depth, record_workspace_outcome},
};
use crate::{
    indexing::{
        FeatureIndexError,
        FileParameterEvidence,
        RustSourceIndexResult,
        RustStepIndexError,
        index_feature_source,
        index_rust_file_with_bindings,
        index_rust_source_with_bindings,
    },
    server::ServerState,
};
/// Handle `textDocument/didSave` notifications.
///
/// When a saved document is a `.feature` file or a Rust source file, the
/// server parses and indexes it. After successful indexing, diagnostics are
/// computed and published. Parse failures are logged but do not produce
/// diagnostics. A failed Rust save is one coherent transition: the file's
/// scenario bindings, step index, and compiled steps are all discarded so no
/// feature resolves against a half-updated index.
pub fn handle_did_save_text_document(state: &mut ServerState, params: DidSaveTextDocumentParams) {
    if state.workspace_lifecycle().preparation_pending() {
        let deferred = state.workspace_lifecycle_mut().defer_save(params);
        match deferred {
            Ok(depth) => {
                record_workspace_outcome("deferred-save", "queued");
                record_deferred_save_depth(depth);
            }
            Err(reason) => {
                record_workspace_outcome("deferred-save", reason.metric_outcome());
                record_deferred_save_depth(state.workspace_lifecycle().deferred_count());
                warn!(
                    ?reason,
                    "discarding deferred didSave because its bounded queue is full"
                );
            }
        }
        return;
    }
    index_saved_document(state, params);
}

/// Route a saved document to the appropriate indexing pipeline.
pub(super) fn index_saved_document(state: &mut ServerState, params: DidSaveTextDocumentParams) {
    let uri = params.text_document.uri;
    let Ok(path) = uri.to_file_path() else {
        debug!(%uri, "ignoring didSave for non-file URI");
        return;
    };

    if has_extension(&path, "feature") {
        handle_feature_file_save(state, &path, params.text.as_deref());
    } else if has_extension(&path, "rs") {
        handle_rust_file_save(state, &path, params.text.as_deref());
    }
}

/// Index either supplied document text or the file on disk.
fn index_saved_source<T, E>(
    path: &std::path::Path,
    text: Option<&str>,
    index_file: impl FnOnce(&std::path::Path) -> Result<T, E>,
    index_source: impl FnOnce(std::path::PathBuf, &str) -> Result<T, E>,
) -> Result<T, E> {
    text.map_or_else(
        || index_file(path),
        |source| index_source(path.to_path_buf(), source),
    )
}

/// Index a saved feature file and publish its resulting diagnostics.
fn handle_feature_file_save(state: &mut ServerState, path: &std::path::Path, text: Option<&str>) {
    let index_result = index_saved_source(
        path,
        text,
        |path| state.index_feature_file(path),
        index_feature_source,
    );

    apply_feature_index_result(
        state,
        path,
        index_result,
        FeatureDiagnosticPublication::Immediate,
    );
}

/// Apply a feature indexing result and publish immediate diagnostics.
pub(super) fn apply_feature_index_result(
    state: &mut ServerState,
    path: &std::path::Path,
    index_result: Result<crate::indexing::FeatureFileIndex, FeatureIndexError>,
    diagnostic_publication: FeatureDiagnosticPublication,
) {
    apply_index_result(
        SavePipeline {
            state,
            path,
            diagnostic_publication,
            outcomes: IndexOutcomeMapping {
                operation: "feature",
                outcome_for_error: feature_indexing_outcome,
            },
        },
        index_result,
        |state, path, index, publication| {
            debug!(
                path = %path.display(),
                steps = index.steps.len(),
                examples = index.example_columns.len(),
                "indexed feature file"
            );
            state.upsert_feature_index(index);
            // The feature index is the input whose path decides which scenario
            // bindings select a scope, so this mutation is the first point at
            // which a conflict can be announced without a read emitting it.
            state.report_scope_conflict(path);
            if matches!(publication, FeatureDiagnosticPublication::Immediate) {
                publish_feature_diagnostics(state, path);
            }
        },
        |state, path, err| {
            warn!(path = %path.display(), error = %err, "failed to index feature file");
            // A source that grew past the index limit makes the retained spans
            // stale. Drop the old index and clear its diagnostics so navigation
            // cannot resolve steps that no longer exist.
            if matches!(err, FeatureIndexError::SourceTooLarge { .. }) {
                state.remove_feature_index(path);
                clear_feature_index_diagnostics(state, path);
            }
        },
    );
}

/// Index a saved Rust file and publish its resulting diagnostics.
fn handle_rust_file_save(state: &mut ServerState, path: &std::path::Path, text: Option<&str>) {
    let index_result = index_saved_source(
        path,
        text,
        index_rust_file_with_bindings,
        index_rust_source_with_bindings,
    );

    apply_rust_source_index_result(
        state,
        path,
        index_result,
        FeatureDiagnosticPublication::Immediate,
    );
}

/// Apply internal scenario bindings before the existing Rust step-index result.
pub(super) fn apply_rust_source_index_result(
    state: &mut ServerState,
    path: &std::path::Path,
    index_result: Result<RustSourceIndexResult, RustStepIndexError>,
    diagnostic_publication: FeatureDiagnosticPublication,
) {
    let step_result = match index_result {
        Ok(result) => {
            let RustSourceIndexResult {
                steps,
                scenario_bindings,
                scenario_binding_diagnostics,
                parameter_evidence,
            } = result;
            state.upsert_rust_scenario_bindings(path, scenario_bindings);
            // Bindings decide which closed scope a feature selects, so a Rust
            // save can both create and resolve a conflict. Publishing here
            // keeps the warning off the read paths.
            state.report_indexed_scope_conflicts();
            for diagnostic in scenario_binding_diagnostics {
                record_indexing_outcome("scenario-binding", diagnostic.failure_category());
                diagnostic.emit_warning();
            }
            (Ok(steps), parameter_evidence)
        }
        Err(error) => {
            state.upsert_rust_scenario_bindings(path, Vec::new());
            state.report_indexed_scope_conflicts();
            (Err(error), FileParameterEvidence::default())
        }
    };
    let (step_result, parameter_evidence) = step_result;
    apply_rust_index_result(
        state,
        path,
        step_result,
        parameter_evidence,
        diagnostic_publication,
    );
}

#[cfg(test)]
mod tests {
    //! Recorder-backed tests for language-server indexing metrics.

    use std::sync::{Arc, Mutex};

    use ::metrics::{
        Counter,
        CounterFn,
        Gauge,
        Histogram,
        Key,
        KeyName,
        Metadata,
        Recorder,
        SharedString,
        Unit,
        with_local_recorder,
    };
    use tempfile::TempDir;

    use super::{indexing_metrics::INDEXING_COUNTER, *};
    use crate::{
        config::ServerConfig,
        discovery::WorkspaceInfo,
        lsp::{TextDocumentIdentifier, Url},
        server::ServerState,
    };

    #[derive(Default)]
    struct IndexingRecorder {
        outcomes: Arc<Mutex<Vec<(String, String, u64)>>>,
        counters: Arc<Mutex<Vec<RegisteredCounter>>>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct RegisteredCounter {
        name: String,
        labels: Vec<(String, String)>,
    }

    struct RecordedCounter {
        outcomes: Arc<Mutex<Vec<(String, String, u64)>>>,
        operation: String,
        outcome: String,
    }

    impl CounterFn for RecordedCounter {
        fn increment(&self, value: u64) {
            let mut outcomes = self.outcomes.lock_ignoring_poison();
            let Some((_, _, count)) = outcomes.iter_mut().find(|(operation, outcome, _)| {
                operation == &self.operation && outcome == &self.outcome
            }) else {
                outcomes.push((self.operation.clone(), self.outcome.clone(), value));
                return;
            };
            *count += value;
        }

        fn absolute(&self, value: u64) {
            let mut outcomes = self.outcomes.lock_ignoring_poison();
            let Some((_, _, count)) = outcomes.iter_mut().find(|(operation, outcome, _)| {
                operation == &self.operation && outcome == &self.outcome
            }) else {
                outcomes.push((self.operation.clone(), self.outcome.clone(), value));
                return;
            };
            *count = (*count).max(value);
        }
    }

    impl IndexingRecorder {
        fn count(&self, operation: &str, outcome: &str) -> u64 {
            let outcomes = self.outcomes.lock_ignoring_poison();
            outcomes
                .iter()
                .find_map(|(recorded_operation, recorded_outcome, count)| {
                    (recorded_operation == operation && recorded_outcome == outcome)
                        .then_some(*count)
                })
                .unwrap_or_default()
        }

        fn registered_counters(&self) -> Vec<RegisteredCounter> {
            let counters = self.counters.lock_ignoring_poison();
            counters.clone()
        }
    }

    impl Recorder for IndexingRecorder {
        fn describe_counter(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

        fn describe_gauge(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

        fn describe_histogram(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

        fn register_counter(&self, key: &Key, _: &Metadata<'_>) -> Counter {
            if key.name() != INDEXING_COUNTER {
                return Counter::noop();
            }
            let operation = key
                .labels()
                .find(|label| label.key() == "operation")
                .map(|label| label.value().to_owned());
            let outcome = key
                .labels()
                .find(|label| label.key() == "outcome")
                .map(|label| label.value().to_owned());
            let mut labels: Vec<_> = key
                .labels()
                .map(|label| (label.key().to_owned(), label.value().to_owned()))
                .collect();
            labels.sort_unstable();
            let mut counters = self.counters.lock_ignoring_poison();
            counters.push(RegisteredCounter {
                name: key.name().to_owned(),
                labels,
            });
            drop(counters);
            match (operation, outcome) {
                (Some(operation), Some(outcome)) => Counter::from_arc(Arc::new(RecordedCounter {
                    outcomes: Arc::clone(&self.outcomes),
                    operation,
                    outcome,
                })),
                _ => Counter::noop(),
            }
        }

        fn register_gauge(&self, _: &Key, _: &Metadata<'_>) -> Gauge { Gauge::noop() }

        fn register_histogram(&self, _: &Key, _: &Metadata<'_>) -> Histogram { Histogram::noop() }
    }

    fn did_save_params(path: &std::path::Path, text: Option<&str>) -> DidSaveTextDocumentParams {
        let Ok(uri) = Url::from_file_path(path) else {
            panic!("test path must convert to URI: {}", path.display());
        };
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: text.map(str::to_owned),
        }
    }

    mod metrics;
}
