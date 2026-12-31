//! Table and docstring expectation validation diagnostics.
//!
//! This module validates that feature steps have tables and docstrings that
//! match what the corresponding Rust implementation expects.

use std::sync::Arc;

use rstest_bdd_patterns::{CandidateRank, CandidateResolution, resolve_candidates};

use super::{
    CODE_AMBIGUOUS_STEP,
    CODE_DOCSTRING_EXPECTED,
    CODE_DOCSTRING_NOT_EXPECTED,
    CODE_TABLE_EXPECTED,
    CODE_TABLE_NOT_EXPECTED,
    compute::{DiagnosticSpec, FeatureStepDiagnosticKind, build_step_diagnostic},
};
use crate::{
    handlers::util::span_to_lsp_range,
    indexing::{CompiledStepDefinition, FeatureFileIndex, IndexedStep},
    lsp::Diagnostic,
    server::ServerState,
};

/// Compute diagnostics for table/docstring expectation mismatches.
///
/// For each feature step, checks if the step has a table or docstring and
/// whether the matching Rust implementation expects them.
///
/// # Example
///
/// ```no_run
/// use rstest_bdd_server::{
///     config::ServerConfig,
///     indexing::FeatureFileIndex,
///     server::ServerState,
/// };
///
/// let state = ServerState::new(ServerConfig::default());
/// // Obtain a FeatureFileIndex from state.feature_index(path)
/// # let feature_index: FeatureFileIndex = todo!();
///
/// let diagnostics = rstest_bdd_server::handlers::compute_table_docstring_mismatch_diagnostics(
///     &state,
///     &feature_index,
/// );
/// // Returns diagnostics when feature steps have tables/docstrings
/// // but the Rust implementation doesn't expect them (or vice versa)
/// for diag in &diagnostics {
///     println!("{}", diag.message);
/// }
/// ```
#[must_use]
pub fn compute_table_docstring_mismatch_diagnostics(
    state: &ServerState,
    feature_index: &FeatureFileIndex,
) -> Vec<Diagnostic> {
    feature_index
        .steps
        .iter()
        .flat_map(|step| check_table_docstring_mismatches(state, feature_index, step))
        .collect()
}

/// Check a single feature step for table/docstring mismatches.
fn check_table_docstring_mismatches(
    state: &ServerState,
    feature_index: &FeatureFileIndex,
    step: &IndexedStep,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    // Find the best matching implementation
    let matching_impl = find_best_matching_implementation(state, feature_index, step);
    let impl_def = match matching_impl {
        Some(BestMatchingImplementation::Unique(implementation)) => implementation,
        Some(BestMatchingImplementation::Ambiguous(candidates)) => {
            diagnostics.push(build_ambiguous_step_diagnostic(
                feature_index,
                step,
                &candidates,
            ));
            return diagnostics;
        }
        None => {
            // No implementation found - handled by unimplemented step diagnostic
            return diagnostics;
        }
    };

    if let Some(diag) = StepArgumentKind::Table.check_expectation(feature_index, step, &impl_def) {
        diagnostics.push(diag);
    }

    if let Some(diag) =
        StepArgumentKind::Docstring.check_expectation(feature_index, step, &impl_def)
    {
        diagnostics.push(diag);
    }

    diagnostics
}

/// The type of step argument expectation to validate.
enum StepArgumentKind {
    /// Data table expectation.
    Table,
    /// Docstring expectation.
    Docstring,
}

impl StepArgumentKind {
    /// Check if the step's argument matches the implementation's expectation.
    ///
    /// Returns a diagnostic if there's a mismatch:
    /// - Step has the argument but impl doesn't expect it
    /// - Impl expects the argument but step doesn't have it
    fn check_expectation(
        self,
        feature_index: &FeatureFileIndex,
        step: &IndexedStep,
        impl_def: &CompiledStepDefinition,
    ) -> Option<Diagnostic> {
        let (step_has_arg, impl_expects_arg, not_expected_kind, expected_kind) = match self {
            Self::Table => (
                step.table.is_some(),
                impl_def.expects_table,
                FeatureStepDiagnosticKind::TableNotExpected,
                FeatureStepDiagnosticKind::TableExpected,
            ),
            Self::Docstring => (
                step.docstring.is_some(),
                impl_def.expects_docstring,
                FeatureStepDiagnosticKind::DocstringNotExpected,
                FeatureStepDiagnosticKind::DocstringExpected,
            ),
        };

        if step_has_arg && !impl_expects_arg {
            Some(not_expected_kind.build(feature_index, step))
        } else if !step_has_arg && impl_expects_arg {
            Some(expected_kind.build(feature_index, step))
        } else {
            None
        }
    }
}

impl FeatureStepDiagnosticKind {
    /// Build a diagnostic from this kind for the given step.
    fn build(self, feature_index: &FeatureFileIndex, step: &IndexedStep) -> Diagnostic {
        let spec = match self {
            Self::TableNotExpected => DiagnosticSpec {
                code: CODE_TABLE_NOT_EXPECTED,
                message: "Data table provided but step implementation does not expect one"
                    .to_owned(),
                custom_range: step
                    .table
                    .as_ref()
                    .map(|t| span_to_lsp_range(feature_index.line_index(), t.span)),
            },
            Self::TableExpected => DiagnosticSpec {
                code: CODE_TABLE_EXPECTED,
                message: "Step implementation expects a data table but none is provided".to_owned(),
                custom_range: None,
            },
            Self::DocstringNotExpected => DiagnosticSpec {
                code: CODE_DOCSTRING_NOT_EXPECTED,
                message: "Doc string provided but step implementation does not expect one"
                    .to_owned(),
                custom_range: step
                    .docstring
                    .as_ref()
                    .map(|d| span_to_lsp_range(feature_index.line_index(), d.span)),
            },
            Self::DocstringExpected => DiagnosticSpec {
                code: CODE_DOCSTRING_EXPECTED,
                message: "Step implementation expects a doc string but none is provided".to_owned(),
                custom_range: None,
            },
            // UnimplementedStep is handled in compute.rs
            Self::UnimplementedStep { .. } => {
                unreachable!("UnimplementedStep should not be built via table_docstring module")
            }
        };

        build_step_diagnostic(feature_index, step, spec)
    }
}

/// Highest-specificity resolution outcome for a feature step.
enum BestMatchingImplementation {
    /// One highest-specificity matching definition.
    Unique(Arc<CompiledStepDefinition>),
    /// Every definition tied at the highest specificity.
    Ambiguous(Vec<Arc<CompiledStepDefinition>>),
}
/// Find the resolved winning Rust implementation(s) for a feature step.
fn find_best_matching_implementation(
    state: &ServerState,
    feature_index: &FeatureFileIndex,
    step: &IndexedStep,
) -> Option<BestMatchingImplementation> {
    // A conflict leaves no candidate to compare against. The warning belongs
    // to the indexing boundary, so this diagnostic read emits nothing.
    let candidates = state
        .steps_for_feature_keyword_with_scores(&feature_index.path, step.step_type)
        .ok()?;
    let eligible: Vec<_> = candidates
        .into_iter()
        .filter(|(compiled, _)| {
            compiled.regex.is_match(&step.text) || compiled.pattern == step.text
        })
        .collect();
    let ranks: Vec<CandidateRank> = eligible
        .iter()
        .map(|(compiled, score)| {
            if compiled.pattern == step.text {
                CandidateRank::exact(*score)
            } else {
                CandidateRank::regex(*score)
            }
        })
        .collect();
    match resolve_candidates(&ranks) {
        CandidateResolution::Missing => None,
        CandidateResolution::Unique(index) => eligible
            .get(index)
            .map(|(compiled, _)| BestMatchingImplementation::Unique(Arc::clone(compiled))),
        CandidateResolution::Tied(indices) => {
            let ambiguous = indices
                .iter()
                .filter_map(|index| eligible.get(*index))
                .map(|(compiled, _)| Arc::clone(compiled))
                .collect();
            Some(BestMatchingImplementation::Ambiguous(ambiguous))
        }
    }
}

/// Build a diagnostic for definitions tied at the highest specificity.
fn build_ambiguous_step_diagnostic(
    feature_index: &FeatureFileIndex,
    step: &IndexedStep,
    candidates: &[Arc<CompiledStepDefinition>],
) -> Diagnostic {
    let mut definitions = candidates
        .iter()
        .map(|candidate| {
            format!(
                "{} `{}` ({}:{}:{})",
                candidate.library,
                candidate.pattern,
                candidate.source_path.display(),
                candidate.attribute_span.start_line,
                candidate.attribute_span.start_column
            )
        })
        .collect::<Vec<_>>();
    definitions.sort_unstable();
    let definitions = definitions.join(", ");
    build_step_diagnostic(
        feature_index,
        step,
        DiagnosticSpec {
            code: CODE_AMBIGUOUS_STEP,
            message: format!("Ambiguous step implementation: tied definitions in {definitions}"),
            custom_range: None,
        },
    )
}
