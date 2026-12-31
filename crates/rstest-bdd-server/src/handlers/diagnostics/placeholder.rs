//! Placeholder count validation diagnostics.
//!
//! This module reports a step definition whose signature provably under-binds
//! its pattern. The binding decision comes from the shared derivation in
//! `rstest-bdd-patterns`, fed with the pattern's compiled projection and the
//! private parameter-role evidence captured while indexing the signature. The
//! diagnostic therefore agrees with the macro's classifier and never guesses
//! when the indexed evidence is incomplete.
//!
//! A warning is emitted only when the evidence is complete and the derivation
//! proves at least one placeholder unclaimed. A `#[step_args]` bundle supplies
//! every placeholder at once, a repeated occurrence name needs only one
//! parameter, and an unrecognized signature suppresses the warning rather than
//! risking a false arity mismatch.

use std::path::Path;

use rstest_bdd_patterns::binding::{ArityCheck, PatternBinding, arity_check, derive_bindings};

use super::{CODE_PLACEHOLDER_COUNT_MISMATCH, DIAGNOSTIC_SOURCE, compute::step_type_to_attribute};
use crate::{
    indexing::{CompiledStepDefinition, StepParameterEvidence},
    lsp::{Diagnostic, DiagnosticSeverity},
    server::ServerState,
};

/// Compute diagnostics for provable signature mismatches in step definitions.
///
/// Each step definition's pattern is projected through the shared compiler and
/// its parameters are bound through the shared derivation. A diagnostic is
/// emitted only when the index captured complete parameter evidence and a
/// placeholder is provably unclaimed.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
///
/// use rstest_bdd_server::{config::ServerConfig, server::ServerState};
///
/// let state = ServerState::new(ServerConfig::default());
/// let rust_path = Path::new("steps.rs");
///
/// let diagnostics =
///     rstest_bdd_server::handlers::compute_signature_mismatch_diagnostics(&state, rust_path);
/// for diag in &diagnostics {
///     println!("{}", diag.message);
/// }
/// ```
#[must_use]
pub fn compute_signature_mismatch_diagnostics(
    state: &ServerState,
    rust_path: &Path,
) -> Vec<Diagnostic> {
    let registry = state.step_registry();
    let steps = registry.steps_for_file(rust_path);
    let evidence = registry.evidence_for_file(rust_path);
    steps
        .iter()
        .enumerate()
        .filter_map(|(index, step)| {
            let evidence = evidence.get(index)?;
            check_placeholder_count_mismatch(step, evidence)
        })
        .collect()
}

/// Check one step definition for a provable placeholder arity mismatch.
///
/// Returns `None` when the evidence is incomplete, the pattern is not valid,
/// the signature satisfies the pattern, or a bundle supplies every placeholder.
fn check_placeholder_count_mismatch(
    step_def: &CompiledStepDefinition,
    evidence: &StepParameterEvidence,
) -> Option<Diagnostic> {
    if !evidence.is_complete() {
        return None;
    }
    let binding = PatternBinding::from_compiled(&step_def.compiled);
    let derived = derive_bindings(&binding, evidence.parameters());
    let ArityCheck::Mismatch {
        occurrence_count,
        claimed_parameters,
        ..
    } = arity_check(&derived)
    else {
        return None;
    };
    Some(build_placeholder_mismatch_diagnostic(
        step_def,
        occurrence_count,
        claimed_parameters,
    ))
}

/// Build a diagnostic for a placeholder count mismatch.
fn build_placeholder_mismatch_diagnostic(
    step_def: &CompiledStepDefinition,
    placeholder_count: usize,
    step_arg_count: usize,
) -> Diagnostic {
    let range = step_def.attribute_span.to_lsp_range();

    Diagnostic {
        range,
        severity: Some(DiagnosticSeverity::WARNING),
        code: Some(crate::lsp::NumberOrString::String(
            CODE_PLACEHOLDER_COUNT_MISMATCH.to_owned(),
        )),
        code_description: None,
        source: Some(DIAGNOSTIC_SOURCE.to_owned()),
        message: format!(
            concat!(
                "Placeholder count mismatch: pattern has {} placeholder occurrence(s) but function ",
                "has {} step argument(s) - #[{}(\"{}\")]",
            ),
            placeholder_count,
            step_arg_count,
            step_type_to_attribute(step_def.keyword),
            step_def.pattern
        ),
        related_information: None,
        tags: None,
        data: None,
    }
}
