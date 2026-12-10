//! Handler for `textDocument/definition` requests.
//!
//! This handler supports navigation from a Rust step function to matching
//! feature steps in `.feature` files. When the cursor is on a function
//! annotated with `#[given]`, `#[when]`, or `#[then]`, the handler returns
//! all matching feature step locations.

use std::{path::Path, sync::Arc};

use async_lsp::ResponseError;
use tracing::debug;

use super::{
    navigation::{NavigationGuard, NavigationRequest, run_navigation_handler},
    util::gherkin_span_to_lsp_range,
};
use crate::{
    indexing::CompiledStepDefinition,
    lsp::{GotoDefinitionParams, GotoDefinitionResponse, Location, Url},
    server::ServerState,
};

/// Handle `textDocument/definition` requests.
///
/// When the cursor is on a Rust step function, returns all matching feature
/// step locations. Returns `None` when the cursor is not on a step function
/// or no matches exist.
///
/// # Errors
///
/// Returns an error if the request parameters are invalid.
pub fn handle_definition(
    state: &ServerState,
    params: &GotoDefinitionParams,
) -> Result<Option<GotoDefinitionResponse>, ResponseError> {
    let uri = &params.text_document_position_params.text_document.uri;
    let position = params.text_document_position_params.position;

    Ok(run_navigation_handler(
        NavigationRequest {
            state,
            uri,
            position,
            extension: "rs",
            report_guard: report_definition_guard,
        },
        |state, path, position| {
            let step = find_step_at_position(state, path, position);
            if step.is_none() {
                debug!(?position, "no step definition at cursor position");
            }
            step
        },
        |state, step_def| {
            // Only feature steps matching the cursor step's keyword and
            // pattern are locations the user can navigate to.
            let locations = find_matching_feature_locations(state, step_def);
            if locations.is_empty() {
                debug!(pattern = %step_def.pattern, "no matching feature steps found");
            } else {
                debug!(
                    pattern = %step_def.pattern,
                    count = locations.len(),
                    "found matching feature steps"
                );
            }
            locations
        },
        GotoDefinitionResponse::Array,
    ))
}

/// Emit a definition-navigation guard under this module's tracing target.
///
/// The event is logged here rather than in the template so target-specific
/// subscribers keep seeing `handlers::definition` as the event target.
fn report_definition_guard(guard: NavigationGuard<'_>) {
    match guard {
        NavigationGuard::NonFileUri { uri } => {
            debug!(%uri, "ignoring definition request for non-file URI");
        }
        NavigationGuard::WrongFileKind { path } => {
            debug!(?path, "ignoring definition request for non-Rust file");
        }
    }
}

/// Check if a position falls within an attribute span.
///
/// Returns `true` if the position is within the span boundaries, where the
/// start position is inclusive and the end position is exclusive.
///
/// Both the target position and the span use UTF-16 code unit columns, matching
/// the LSP `Position::character` specification. This allows direct comparison
/// without conversion.
fn position_in_span(
    target_line: u32,
    target_col: u32,
    span: &crate::indexing::RustAttributeSpan,
) -> bool {
    let after_start = target_line > span.start_line
        || (target_line == span.start_line && target_col >= span.start_column);
    let before_end = target_line < span.end_line
        || (target_line == span.end_line && target_col < span.end_column);

    after_start && before_end
}

/// Find the step definition at the given cursor position.
///
/// Uses span-based matching: returns the step whose attribute span contains
/// the cursor position, or when the cursor is on the function signature line.
fn find_step_at_position(
    state: &ServerState,
    path: &Path,
    position: crate::lsp::Position,
) -> Option<Arc<CompiledStepDefinition>> {
    let steps = state.step_registry().steps_for_file(path);
    let target_line = position.line;
    let target_col = position.character;

    for step in steps {
        let span = &step.attribute_span;
        let on_function_line = target_line == span.function_line;
        let in_attribute_span = position_in_span(target_line, target_col, span);

        if on_function_line || in_attribute_span {
            return Some(Arc::clone(step));
        }
    }

    None
}

/// Process a single feature index to find matching step locations.
///
/// Returns a vector of locations for steps that match the given step definition
/// by keyword and regex pattern.
fn process_feature_index(
    state: &ServerState,
    feature_index: &crate::indexing::FeatureFileIndex,
    step_def: &CompiledStepDefinition,
) -> Vec<Location> {
    // A conflicting scope means no candidate is selected. The conflict is
    // announced once, at the indexing boundary, so this read stays silent.
    let Ok(selected) = state.feature_selects_library(&feature_index.path, &step_def.library) else {
        return Vec::new();
    };
    if !selected {
        return Vec::new();
    }
    let Ok(uri) = Url::from_file_path(&feature_index.path) else {
        debug!(
            path = %feature_index.path.display(),
            "failed to convert path to URI"
        );
        return Vec::new();
    };

    feature_index
        .steps
        .iter()
        .filter(|step| step.step_type == step_def.keyword)
        .filter(|step| step_def.regex.is_match(&step.text))
        .map(|step| Location {
            uri: uri.clone(),
            // Convert spans against the indexed source. Reading the file again
            // here would bypass the `WorkspaceRoot` capability boundary and
            // could observe text newer than the index, shifting the reported
            // ranges away from the indexed steps.
            range: gherkin_span_to_lsp_range(&feature_index.source, step.span),
        })
        .collect()
}

/// Find all feature step locations that match the given step definition.
///
/// Matches are determined by:
/// 1. Step type (Given/When/Then) must match
/// 2. The step text must match the compiled regex pattern
fn find_matching_feature_locations(
    state: &ServerState,
    step_def: &CompiledStepDefinition,
) -> Vec<Location> {
    state
        .all_feature_indices()
        .flat_map(|index| process_feature_index(state, index, step_def))
        .collect()
}

#[cfg(test)]
mod tests {
    //! Unit tests for go-to-definition handling.

    use std::path::PathBuf;

    use rstest::{fixture, rstest};
    use tempfile::TempDir;

    use super::*;
    use crate::{
        config::ServerConfig,
        discovery::WorkspaceInfo,
        handlers::handle_did_save_text_document,
        lsp::{DidSaveTextDocumentParams, Position, TextDocumentIdentifier},
    };

    #[rstest_bdd_test_macros::allow_fixture_expansion_lints]
    #[fixture]
    fn test_state() -> ServerState { ServerState::new(ServerConfig::default()) }

    #[rstest]
    fn find_step_at_position_returns_none_for_empty_registry(test_state: ServerState) {
        let path = PathBuf::from("/tmp/steps.rs");
        let position = Position::new(0, 0);
        assert!(find_step_at_position(&test_state, &path, position).is_none());
    }

    #[rstest]
    fn find_step_at_position_returns_step_on_matching_line() {
        let dir = TempDir::new().expect("temp dir");
        let rust_path = dir.path().join("steps.rs");
        std::fs::write(
            &rust_path,
            concat!(
                "use rstest_bdd_macros::given;\n",
                "\n",
                "#[given(\"a step\")]\n",
                "fn a_step() {}\n",
            ),
        )
        .expect("write rust file");

        let uri = Url::from_file_path(&rust_path).expect("file URI");
        let params = DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: None,
        };

        let mut state = ServerState::new(ServerConfig::default());
        handle_did_save_text_document(&mut state, params);

        // Line 2 (0-indexed) is "#[given("a step")]" - the attribute span
        let position = Position::new(2, 0);
        let step = find_step_at_position(&state, &rust_path, position);
        assert!(step.is_some());
        assert_eq!(step.expect("step").pattern, "a step");
    }

    #[rstest]
    fn find_matching_feature_locations_matches_by_keyword_and_pattern() {
        let dir = TempDir::new().expect("temp dir");

        // Create feature file
        let feature_path = dir.path().join("test.feature");
        std::fs::write(
            &feature_path,
            concat!(
                "Feature: test\n",
                "  Scenario: s\n",
                "    Given a step\n",
                "    When a step\n",
            ),
        )
        .expect("write feature file");

        // Create Rust file with Given step
        let rust_path = dir.path().join("steps.rs");
        std::fs::write(
            &rust_path,
            concat!(
                "use rstest_bdd_macros::given;\n",
                "\n",
                "#[given(\"a step\")]\n",
                "fn a_step() {}\n",
            ),
        )
        .expect("write rust file");

        let mut state = ServerState::new(ServerConfig::default());
        state
            .set_workspace_info(WorkspaceInfo {
                root: dir.path().to_path_buf(),
                packages: Vec::new(),
            })
            .expect("configure workspace root");

        // Index both files
        let feature_uri = Url::from_file_path(&feature_path).expect("feature URI");
        handle_did_save_text_document(
            &mut state,
            DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: feature_uri },
                text: None,
            },
        );

        let rust_uri = Url::from_file_path(&rust_path).expect("rust URI");
        handle_did_save_text_document(
            &mut state,
            DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: rust_uri },
                text: None,
            },
        );

        // Get the compiled step
        let steps = state.step_registry().steps_for_file(&rust_path);
        assert_eq!(steps.len(), 1);
        let step_def = steps.first().expect("at least one step");

        // Find matching locations
        let locations = find_matching_feature_locations(&state, step_def);

        // Should match only the Given step, not the When step
        assert_eq!(locations.len(), 1);
        let loc = locations.first().expect("at least one location");
        assert!(loc.uri.path().ends_with("test.feature"));
        assert_eq!(loc.range.start.line, 2); // "Given a step" is on line 2 (0-indexed)
    }
}
