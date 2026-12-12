//! Diagnostic publishing via LSP.
//!
//! This module handles publishing diagnostics to the LSP client via
//! `textDocument/publishDiagnostics` notifications. All publishing flows
//! through the canonical [`publish_with`] boundary: one place owns the
//! client/URI guards, parameter construction, notification, and error
//! logging. The per-file-kind functions only differ in the diagnostics they
//! compute.

use std::path::Path;

use tracing::{debug, warn};

use super::{
    CODE_INVALID_STEP_ATTRIBUTE_ARGUMENTS,
    CODE_MULTIPLE_STEP_ATTRIBUTES,
    DIAGNOSTIC_SOURCE,
    compute::{compute_unimplemented_step_diagnostics, compute_unused_step_diagnostics},
    placeholder::compute_signature_mismatch_diagnostics,
    scenario_outline::compute_scenario_outline_column_diagnostics,
    table_docstring::compute_table_docstring_mismatch_diagnostics,
};
use crate::{
    indexing::RustStepIndexDiagnostic,
    lsp::{Diagnostic, PublishDiagnosticsParams, Url, notification},
    server::ServerState,
};

/// Compute all diagnostics for a feature file, or `None` when the file has
/// no feature index (in which case nothing is published, preserving any
/// previously published diagnostics).
fn compute_feature_file_diagnostics(
    state: &ServerState,
    feature_path: &Path,
) -> Option<Vec<Diagnostic>> {
    let Some(feature_index) = state.feature_index(feature_path) else {
        debug!(path = %feature_path.display(), "no feature index for diagnostics");
        return None;
    };
    let mut diagnostics = compute_unimplemented_step_diagnostics(state, feature_index);
    diagnostics.extend(compute_table_docstring_mismatch_diagnostics(
        state,
        feature_index,
    ));
    diagnostics.extend(compute_scenario_outline_column_diagnostics(feature_index));
    Some(diagnostics)
}

/// Compute all diagnostics for a Rust step definition file.
///
/// An empty vector is still published so stale diagnostics are cleared.
pub(super) fn compute_rust_file_diagnostics(
    state: &ServerState,
    rust_path: &Path,
    indexing_diagnostics: &[RustStepIndexDiagnostic],
) -> Vec<Diagnostic> {
    let mut diagnostics: Vec<_> = indexing_diagnostics
        .iter()
        .map(build_rust_index_diagnostic)
        .collect();
    diagnostics.extend(compute_unused_step_diagnostics(state, rust_path));
    diagnostics.extend(compute_signature_mismatch_diagnostics(state, rust_path));
    diagnostics
}

/// Convert a recoverable Rust indexing failure into an LSP warning.
///
/// Indexing diagnostics identify the affected function but do not retain a
/// source span, so the LSP range is the document origin.
pub(super) fn build_rust_index_diagnostic(diagnostic: &RustStepIndexDiagnostic) -> Diagnostic {
    let code = match diagnostic {
        RustStepIndexDiagnostic::MultipleStepAttributes { .. } => CODE_MULTIPLE_STEP_ATTRIBUTES,
        RustStepIndexDiagnostic::InvalidStepAttributeArguments { .. } => {
            CODE_INVALID_STEP_ATTRIBUTE_ARGUMENTS
        }
    };

    Diagnostic {
        range: crate::lsp::Range::default(),
        severity: Some(crate::lsp::DiagnosticSeverity::WARNING),
        code: Some(crate::lsp::NumberOrString::String(code.to_owned())),
        code_description: None,
        source: Some(DIAGNOSTIC_SOURCE.to_owned()),
        message: diagnostic.to_string(),
        related_information: None,
        tags: None,
        data: None,
    }
}

/// Lift [`compute_rust_file_diagnostics`] into the shape `prepare_publish`
/// expects for payload tests.
///
/// Rust files always publish — an empty vector clears stale diagnostics — so
/// this never yields `None`.
#[cfg(test)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the compute contract, where None skips publishing entirely"
)]
fn compute_rust_file_diagnostics_without_indexing_errors(
    state: &ServerState,
    rust_path: &Path,
) -> Option<Vec<Diagnostic>> {
    Some(compute_rust_file_diagnostics(state, rust_path, &[]))
}

/// Build the publish parameters for `path` from a computation, without
/// performing any I/O towards the client.
///
/// Returns `None` (publishing is skipped) when `compute` declines to produce
/// diagnostics or when `path` cannot be converted to a URI. An empty
/// diagnostics vector still yields parameters, because publishing an empty
/// array clears previously published diagnostics.
///
/// Separated from [`publish_with`] so tests can pin the published payload
/// without a client socket.
fn prepare_publish(
    state: &ServerState,
    path: &Path,
    compute: impl FnOnce(&ServerState, &Path) -> Option<Vec<Diagnostic>>,
) -> Option<PublishDiagnosticsParams> {
    let diagnostics = compute(state, path)?;
    let Ok(uri) = Url::from_file_path(path) else {
        warn!(path = %path.display(), "cannot convert path to URI");
        return None;
    };
    Some(PublishDiagnosticsParams::new(uri, diagnostics, None))
}

/// Canonical publish boundary: guard the client socket, build parameters via
/// [`prepare_publish`], send the notification, and log failures.
///
/// All diagnostic publishing must flow through this helper so the guards,
/// parameter construction, and error logging exist exactly once; see the
/// developers' guide for ownership and permitted call-sites.
pub(super) fn publish_with(
    state: &ServerState,
    path: &Path,
    failure_message: &'static str,
    compute: impl FnOnce(&ServerState, &Path) -> Option<Vec<Diagnostic>>,
) {
    let Some(client) = state.client() else {
        debug!("no client socket available for publishing diagnostics");
        return;
    };
    let Some(params) = prepare_publish(state, path, compute) else {
        return;
    };
    if let Err(err) = client.notify::<notification::PublishDiagnostics>(params) {
        warn!(error = %err, "{}", failure_message);
    }
}

/// Publish diagnostics for a single feature file.
///
/// Computes diagnostics for:
/// - Unimplemented steps
/// - Table/docstring expectation mismatches
/// - Scenario outline column mismatches
///
/// Publishes them via the client socket. Publishes an empty array if no issues
/// are found, clearing any previous diagnostics.
pub fn publish_feature_diagnostics(state: &ServerState, feature_path: &Path) {
    publish_with(
        state,
        feature_path,
        "failed to publish feature diagnostics",
        compute_feature_file_diagnostics,
    );
}

/// Clear all feature-file diagnostics after a fatal indexing failure.
///
/// The retained index may still yield diagnostics, so this deliberately
/// bypasses index-derived computation and publishes an empty vector for the
/// affected document.
pub(crate) fn clear_feature_index_diagnostics(state: &ServerState, feature_path: &Path) {
    publish_with(
        state,
        feature_path,
        "failed to clear feature diagnostics",
        |_, _| Some(Vec::new()),
    );
}

/// Publish diagnostics for all feature files.
///
/// Called when a Rust file is saved, as step definition changes may affect
/// which feature steps are unimplemented.
pub fn publish_all_feature_diagnostics(state: &ServerState) {
    // Collect paths first to avoid borrowing issues
    let feature_paths: Vec<_> = state
        .all_feature_indices()
        .map(|index| index.path.clone())
        .collect();

    for path in feature_paths {
        publish_feature_diagnostics(state, &path);
    }
}

#[cfg(test)]
mod tests;
