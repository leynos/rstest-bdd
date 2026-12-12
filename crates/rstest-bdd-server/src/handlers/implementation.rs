//! Handler for `textDocument/implementation` requests.
//!
//! This handler supports navigation from a feature step in a `.feature` file
//! to all matching Rust step implementations. When the cursor is on a step
//! line in a feature file, the handler returns the locations of all Rust
//! functions that implement that step.

use std::sync::Arc;

use async_lsp::ResponseError;
use tracing::debug;

use super::{
    navigation::{NavigationGuard, NavigationRequest, run_navigation_handler},
    util::position_to_byte_offset,
};
use crate::{
    indexing::{CompiledStepDefinition, FeatureFileIndex, IndexedStep},
    lsp::{
        Location,
        Position,
        Range,
        Url,
        request::{GotoImplementationParams, GotoImplementationResponse},
    },
    server::ServerState,
};

/// Handle `textDocument/implementation` requests.
///
/// When the cursor is on a feature step, returns all matching Rust
/// implementation locations. Returns `None` when the cursor is not on a step
/// or no implementations exist.
///
/// # Errors
///
/// Returns an error if the request parameters are invalid.
pub fn handle_implementation(
    state: &ServerState,
    params: &GotoImplementationParams,
) -> Result<Option<GotoImplementationResponse>, ResponseError> {
    let uri = &params.text_document_position_params.text_document.uri;
    let position = params.text_document_position_params.position;

    Ok(run_navigation_handler(
        NavigationRequest {
            state,
            uri,
            position,
            extension: "feature",
            report_guard: report_implementation_guard,
        },
        |state, path, position| {
            let Some(feature_index) = state.feature_index(path) else {
                debug!(?path, "no feature index found for file");
                return None;
            };
            let step = find_step_at_position(feature_index, position);
            if step.is_none() {
                debug!(?position, "no step at cursor position");
            }
            step.map(|step| CursorStep {
                feature_index,
                step,
            })
        },
        |state, cursor| {
            let locations = find_matching_rust_locations(state, cursor.feature_index, cursor.step);
            if locations.is_empty() {
                debug!(
                    step_text = %cursor.step.text,
                    "no matching Rust implementations found"
                );
            } else {
                debug!(
                    step_text = %cursor.step.text,
                    count = locations.len(),
                    "found matching Rust implementations"
                );
            }
            locations
        },
        GotoImplementationResponse::Array,
    ))
}

/// Emit an implementation-navigation guard under this module's tracing target.
///
/// The event is logged here rather than in the template so target-specific
/// subscribers keep seeing `handlers::implementation` as the event target.
fn report_implementation_guard(guard: NavigationGuard<'_>) {
    match guard {
        NavigationGuard::NonFileUri { uri } => {
            debug!(%uri, "ignoring implementation request for non-file URI");
        }
        NavigationGuard::WrongFileKind { path } => {
            debug!(
                ?path,
                "ignoring implementation request for non-feature file"
            );
        }
    }
}

/// A feature step located at the cursor together with its owning index.
struct CursorStep<'a> {
    /// Index that owns the step; its path selects the applicable library.
    feature_index: &'a FeatureFileIndex,
    /// The step whose span contains the cursor.
    step: &'a IndexedStep,
}

/// Find the step at the given cursor position.
///
/// Converts the LSP position to a byte offset through the cached line index
/// and finds the step whose span contains that offset.
fn find_step_at_position(index: &FeatureFileIndex, position: Position) -> Option<&IndexedStep> {
    let byte_offset = position_to_byte_offset(&index.line_index, &index.source, position);

    index
        .steps
        .iter()
        .find(|step| step.span.start <= byte_offset && byte_offset < step.span.end)
}

/// Find all Rust implementation locations that match the given feature step.
///
/// Matches are determined by:
/// 1. Step type (Given/When/Then) must match
/// 2. The step text must match the compiled regex pattern
fn find_matching_rust_locations(
    state: &ServerState,
    feature_index: &FeatureFileIndex,
    step: &IndexedStep,
) -> Vec<Location> {
    // A conflicting scope yields no candidates. Announcement belongs to the
    // indexing boundary, so answering this request emits nothing.
    let Ok(candidates) = state.steps_for_feature_keyword(&feature_index.path, step.step_type)
    else {
        return Vec::new();
    };
    candidates
        .into_iter()
        .filter(|compiled| compiled.regex.is_match(&step.text))
        .filter_map(build_rust_location)
        .collect()
}

/// Build an LSP Location for a Rust step definition.
///
/// The location points to the function signature line in the Rust source file.
/// The range covers the function line (column 0 to end of next line), which
/// provides a natural jump target for navigation.
fn build_rust_location(step_def: &Arc<CompiledStepDefinition>) -> Option<Location> {
    let uri = Url::from_file_path(&step_def.source_path).ok()?;

    let fn_line = step_def.attribute_span.function_line;
    let range = Range {
        start: Position::new(fn_line, 0),
        end: Position::new(fn_line + 1, 0),
    };

    Some(Location { uri, range })
}

#[cfg(test)]
mod tests {
    //! Unit tests for go-to-implementation handling.

    use std::path::PathBuf;

    use gherkin::Span;
    use line_index::LineIndex;
    use rstest::{fixture, rstest};
    use tempfile::TempDir;

    use super::*;
    use crate::{
        config::ServerConfig,
        discovery::WorkspaceInfo,
        handlers::handle_did_save_text_document,
        lsp::{DidSaveTextDocumentParams, TextDocumentIdentifier},
    };

    /// Shared temporary workspace and configured server state for lookup tests.
    struct ImplementationWorkspace {
        /// Root directory retained for the test lifetime.
        directory: TempDir,
        /// Server state configured to index files below the root directory.
        state: ServerState,
    }

    /// Create a workspace whose server can index test feature and Rust sources.
    #[rstest_bdd_test_macros::allow_fixture_expansion_lints]
    #[fixture]
    fn implementation_workspace() -> Result<ImplementationWorkspace, Box<dyn std::error::Error>> {
        let directory = TempDir::new()?;
        let mut state = ServerState::new(ServerConfig::default());
        state.set_workspace_info(WorkspaceInfo {
            root: directory.path().to_path_buf(),
            packages: Vec::new(),
        })?;
        Ok(ImplementationWorkspace { directory, state })
    }

    #[test]
    fn find_step_at_position_returns_none_for_empty_index() {
        let source = "Feature: test\n";
        let index = FeatureFileIndex {
            path: PathBuf::from("/tmp/test.feature"),
            source: source.to_owned(),
            line_index: LineIndex::new(source),
            steps: Vec::new(),
            example_columns: Vec::new(),
            scenario_outlines: Vec::new(),
        };
        let position = Position::new(0, 0);
        assert!(
            find_step_at_position(&index, position).is_none(),
            "an empty feature index must return no step"
        );
    }

    #[test]
    fn find_step_at_position_returns_step_on_matching_position() {
        use gherkin::StepType;

        use crate::indexing::IndexedStep;

        let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
        let index = FeatureFileIndex {
            path: PathBuf::from("/tmp/test.feature"),
            source: source.to_owned(),
            line_index: LineIndex::new(source),
            steps: vec![IndexedStep {
                keyword: "Given".to_owned(),
                step_type: StepType::Given,
                text: "a step".to_owned(),
                span: Span { start: 32, end: 44 },
                docstring: None,
                table: None,
            }],
            example_columns: Vec::new(),
            scenario_outlines: Vec::new(),
        };
        // Position on the step line (line 2, column 4 = "Given")
        let position = Position::new(2, 4);
        let step = find_step_at_position(&index, position);
        assert!(step.is_some());
        assert_eq!(step.expect("step").text, "a step");
    }

    #[rstest]
    fn find_matching_rust_locations_matches_by_keyword_and_pattern(
        implementation_workspace: Result<ImplementationWorkspace, Box<dyn std::error::Error>>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let ImplementationWorkspace {
            directory,
            mut state,
        } = implementation_workspace?;

        // Create feature file
        let feature_path = directory.path().join("test.feature");
        std::fs::write(
            &feature_path,
            concat!(
                "Feature: test\n",
                "  Scenario: s\n",
                "    Given a step\n",
                "    When a step\n",
            ),
        )?;

        // Create Rust file with Given step
        let rust_path = directory.path().join("steps.rs");
        std::fs::write(
            &rust_path,
            concat!(
                "use rstest_bdd_macros::given;\n",
                "\n",
                "#[given(\"a step\")]\n",
                "fn a_step() {}\n",
            ),
        )?;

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

        // Get the indexed feature step
        let feature_index = state.feature_index(&feature_path).expect("feature index");
        let given_step = feature_index
            .steps
            .iter()
            .find(|s| s.step_type == gherkin::StepType::Given)
            .expect("Given step");

        // Find matching locations
        let locations = find_matching_rust_locations(&state, feature_index, given_step);

        // Should find the Rust implementation
        assert_eq!(locations.len(), 1);
        let loc = locations.first().expect("at least one location");
        assert!(loc.uri.path().ends_with("steps.rs"));
        // Range covers the function line (line 3) with a full line range
        assert_eq!(loc.range.start.line, 3);
        assert_eq!(loc.range.start.character, 0);
        assert_eq!(loc.range.end.line, 4);
        assert_eq!(loc.range.end.character, 0);
        Ok(())
    }

    #[rstest]
    fn find_matching_rust_locations_respects_selected_libraries(
        implementation_workspace: Result<ImplementationWorkspace, Box<dyn std::error::Error>>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let ImplementationWorkspace {
            directory,
            mut state,
        } = implementation_workspace?;
        let feature_path = directory.path().join("test.feature");
        std::fs::write(
            &feature_path,
            "Feature: test\n  Scenario: s\n    Given the domain is empty\n",
        )?;
        let rust_path = directory.path().join("steps.rs");
        std::fs::write(
            &rust_path,
            concat!(
                "#[step_library]\n",
                "mod accounts {\n",
                "    #[given(\"the domain is empty\")]\n",
                "    fn empty() {}\n",
                "}\n",
                "#[step_library]\n",
                "mod filesystem {\n",
                "    #[given(\"the domain is empty\")]\n",
                "    fn empty() {}\n",
                "}\n",
                "#[scenario(path = \"test.feature\", libraries = [accounts])]\n",
                "fn bind() {}\n",
            ),
        )?;
        for path in [&feature_path, &rust_path] {
            let uri = Url::from_file_path(path).expect("file URI");
            handle_did_save_text_document(
                &mut state,
                DidSaveTextDocumentParams {
                    text_document: TextDocumentIdentifier { uri },
                    text: None,
                },
            );
        }

        let feature_index = state.feature_index(&feature_path).expect("feature index");
        let step = feature_index.steps.first().expect("feature step");
        let locations = find_matching_rust_locations(&state, feature_index, step);

        assert_eq!(locations.len(), 1);
        assert_eq!(
            locations
                .first()
                .expect("account implementation")
                .range
                .start
                .line,
            3
        );
        Ok(())
    }
}
