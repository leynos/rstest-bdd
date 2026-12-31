//! Applying a Rust indexing result to server state and publishing diagnostics.
use tracing::{debug, warn};

use super::indexing_metrics::{record_indexing_outcome, rust_indexing_outcome};
use crate::{
    handlers::{
        diagnostics::{
            FeatureDiagnosticPublication,
            clear_rust_index_diagnostics,
            publish_all_feature_diagnostics,
            publish_rust_index_result_diagnostics,
        },
        save_pipeline::{IndexOutcomeMapping, SavePipeline, apply_index_result},
    },
    indexing::{
        FileParameterEvidence,
        RustStepIndexDiagnostic,
        RustStepIndexError,
        RustStepIndexResult,
    },
    server::ServerState,
};

/// Tracing target these events carried before they moved out of the parent
/// module, so target-specific subscribers keep matching them.
const LOG_TARGET: &str = "rstest_bdd_server::handlers::text_document";

/// Apply a Rust indexing result and publish its diagnostics.
pub(in crate::handlers) fn apply_rust_index_result(
    state: &mut ServerState,
    path: &std::path::Path,
    index_result: Result<RustStepIndexResult, RustStepIndexError>,
    parameter_evidence: FileParameterEvidence,
    diagnostic_publication: FeatureDiagnosticPublication,
) {
    apply_index_result(
        SavePipeline {
            state,
            path,
            diagnostic_publication,
            outcomes: IndexOutcomeMapping {
                operation: "rust",
                outcome_for_error: rust_indexing_outcome,
            },
        },
        index_result.map(|result| (result, parameter_evidence)),
        |state, path, (result, evidence), publication| {
            apply_rust_index_success(state, path, result, &evidence, publication);
        },
        apply_rust_index_failure,
    );
}

/// Record, store and publish a successful Rust indexing result.
fn apply_rust_index_success(
    state: &mut ServerState,
    path: &std::path::Path,
    result: RustStepIndexResult,
    parameter_evidence: &FileParameterEvidence,
    diagnostic_publication: FeatureDiagnosticPublication,
) {
    record_rust_diagnostic_outcomes(result.diagnostics.len());
    let index = result.index;
    debug!(
        target: LOG_TARGET,
        path = %path.display(),
        steps = index.step_definitions.len(),
        "indexed rust step file"
    );
    state.upsert_rust_step_index_with_evidence(index, parameter_evidence.as_slice());
    publish_rust_index_result_diagnostics(state, path, &result.diagnostics);
    warn_rust_step_diagnostics(path, &result.diagnostics);
    if matches!(
        diagnostic_publication,
        FeatureDiagnosticPublication::Immediate
    ) {
        publish_all_feature_diagnostics(state);
    }
}

/// Count one outcome per recoverable diagnostic.
///
/// The shared save pipeline records the successful index itself, so this
/// helper deliberately does not count `"success"` a second time.
fn record_rust_diagnostic_outcomes(diagnostic_count: usize) {
    for _ in 0..diagnostic_count {
        record_indexing_outcome("rust", "recoverable-diagnostic");
    }
}

/// Log each recoverable diagnostic raised while indexing a Rust file.
fn warn_rust_step_diagnostics(path: &std::path::Path, diagnostics: &[RustStepIndexDiagnostic]) {
    for diagnostic in diagnostics {
        warn!(target: LOG_TARGET, path = %path.display(), error = %diagnostic, "indexed Rust file with a step diagnostic");
    }
}

/// Drop the failed file's stale index and clear its published diagnostics.
///
/// The shared save pipeline records the failure outcome, so this helper owns
/// only the state cleanup and logging.
fn apply_rust_index_failure(
    state: &mut ServerState,
    path: &std::path::Path,
    err: &RustStepIndexError,
) {
    state.remove_rust_step_index(path);
    clear_rust_index_diagnostics(state, path);
    warn!(target: LOG_TARGET, path = %path.display(), error = %err, "failed to index rust step file");
}
