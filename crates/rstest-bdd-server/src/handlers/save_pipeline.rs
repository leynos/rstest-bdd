//! Applying a completed file-index result through one shared skeleton.
//!
//! Feature and Rust saves both record an indexing outcome before dispatching
//! to pipeline-specific state mutation and diagnostic publication.
//! [`apply_index_result`] owns that common skeleton so neither pipeline can
//! silently omit the metric, while [`IndexOutcomeMapping`] keeps each
//! pipeline's metric labels in its own adapter.

use std::path::Path;

use super::{
    diagnostics::FeatureDiagnosticPublication,
    text_document::indexing_metrics::record_indexing_outcome,
};
use crate::server::ServerState;

/// The metric label and error mapping for one indexing pipeline.
pub(super) struct IndexOutcomeMapping<E> {
    /// Value of the metric's `operation` label, such as `"feature"`.
    pub(super) operation: &'static str,
    /// Maps the pipeline's error to its bounded metric outcome label.
    pub(super) outcome_for_error: fn(&E) -> &'static str,
}

/// Record an index result's metric outcome and dispatch to the pipeline's
/// own success or error handling.
///
/// `on_success` and `on_error` receive the server state and the saved path so
/// each pipeline keeps ownership of its logging, state mutation, and
/// diagnostic publication. In particular, clearing stale diagnostics belongs
/// to the error closure: the Rust pipeline clears them, while the feature
/// pipeline leaves previously published diagnostics alone.
pub(super) fn apply_index_result<T, E>(
    state: &mut ServerState,
    path: &Path,
    index_result: Result<T, E>,
    diagnostic_publication: FeatureDiagnosticPublication,
    outcomes: &IndexOutcomeMapping<E>,
    on_success: impl FnOnce(&mut ServerState, &Path, T, FeatureDiagnosticPublication),
    on_error: impl FnOnce(&mut ServerState, &Path, &E),
) {
    match index_result {
        Ok(value) => {
            record_indexing_outcome(outcomes.operation, "success");
            on_success(state, path, value, diagnostic_publication);
        }
        Err(error) => {
            record_indexing_outcome(outcomes.operation, (outcomes.outcome_for_error)(&error));
            on_error(state, path, &error);
        }
    }
}
