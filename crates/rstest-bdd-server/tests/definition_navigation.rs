//! Behavioural tests for `textDocument/definition` navigation.
//!
//! These tests verify end-to-end navigation from Rust step functions to
//! matching feature steps in `.feature` files.

use rstest_bdd_server::{
    config::ServerConfig,
    discovery::WorkspaceInfo,
    handlers::{handle_definition, handle_did_save_text_document},
    lsp::{
        DidSaveTextDocumentParams,
        GotoDefinitionParams,
        PartialResultParams,
        Position,
        TextDocumentIdentifier,
        TextDocumentPositionParams,
        Url,
        WorkDoneProgressParams,
    },
    server::ServerState,
    test_support::write_workspace_file,
};
use tempfile::TempDir;

#[path = "definition_navigation/utf16_ranges.rs"]
mod utf16_ranges;

/// Helper to create `GotoDefinitionParams` for a given URI and position.
fn make_params(uri: Url, line: u32, character: u32) -> GotoDefinitionParams {
    GotoDefinitionParams {
        text_document_position_params: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri },
            position: Position::new(line, character),
        },
        work_done_progress_params: WorkDoneProgressParams::default(),
        partial_result_params: PartialResultParams::default(),
    }
}

/// Helper function to index a file by simulating a didSave notification.
fn index_file(state: &mut ServerState, path: &std::path::Path) {
    let Ok(uri) = Url::from_file_path(path) else {
        panic!("test file path must convert to URI: {}", path.display());
    };
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: None,
    };
    handle_did_save_text_document(state, params);
}

/// Builder for test scenarios involving definition navigation.
///
/// This struct provides a fluent API for setting up test fixtures with feature
/// files and Rust step definitions, reducing boilerplate across tests.
struct DefinitionTestScenario {
    dir: TempDir,
    feature_files: Vec<(String, String)>,
    rust_file_content: &'static str,
    state: ServerState,
}

impl DefinitionTestScenario {
    /// Creates a new test scenario with an empty setup.
    fn new() -> Self {
        let dir = match TempDir::new() {
            Ok(dir) => dir,
            Err(error) => panic!("create temporary scenario directory: {error}"),
        };
        let mut state = ServerState::new(ServerConfig::default());
        if let Err(error) = state.set_workspace_info(WorkspaceInfo {
            root: dir.path().to_path_buf(),
            packages: Vec::new(),
        }) {
            panic!("configure workspace root: {error}");
        }
        Self {
            dir,
            feature_files: Vec::new(),
            rust_file_content: "",
            state,
        }
    }

    /// Adds a feature file to be created during build.
    fn with_feature(mut self, filename: &str, content: &str) -> Self {
        self.feature_files
            .push((filename.to_owned(), content.to_owned()));
        self
    }

    /// Sets the Rust step definitions file content.
    fn with_rust_steps(mut self, content: &'static str) -> Self {
        self.rust_file_content = content;
        self
    }

    /// Builds the test scenario by creating all files and indexing them.
    ///
    /// Returns a tuple of `(TempDir, PathBuf, ServerState)` where `PathBuf` is
    /// the path to the Rust steps file.
    fn build(mut self) -> (TempDir, std::path::PathBuf, ServerState) {
        // Create and index feature files
        for (filename, content) in &self.feature_files {
            let path = write_workspace_file(&self.dir, filename, content);
            index_file(&mut self.state, &path);
        }

        // Create and index Rust file
        let rust_path = write_workspace_file(&self.dir, "steps.rs", self.rust_file_content);
        index_file(&mut self.state, &rust_path);

        (self.dir, rust_path, self.state)
    }
}

/// Requests definition locations for a position in a Rust file.
///
/// Returns `None` if the handler returns `None`, or extracts the locations
/// array from the response. Panics if the response is not an array variant.
fn get_definition_locations(
    state: &ServerState,
    rust_path: &std::path::Path,
    line: u32,
    character: u32,
) -> Option<Vec<rstest_bdd_server::lsp::Location>> {
    let Ok(rust_uri) = Url::from_file_path(rust_path) else {
        panic!("Rust path must convert to URI: {}", rust_path.display());
    };
    let params = make_params(rust_uri, line, character);
    let response = match handle_definition(state, &params) {
        Ok(response) => response,
        Err(error) => panic!("definition response: {error}"),
    };

    response.map(|resp| match resp {
        rstest_bdd_server::lsp::GotoDefinitionResponse::Array(locs) => locs,
        other => panic!("expected array response, got {other:?}"),
    })
}

#[test]
fn definition_navigates_from_rust_step_to_matching_feature_step() {
    let (_dir, rust_path, state) = DefinitionTestScenario::new()
        .with_feature(
            "test.feature",
            concat!(
                "Feature: test\n",
                "  Scenario: example\n",
                "    Given a user exists\n",
                "    When the user logs in\n",
                "    Then the user is authenticated\n",
            ),
        )
        .with_rust_steps(concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"a user exists\")]\n",
            "fn a_user_exists() {}\n",
        ))
        .build();

    let locations =
        get_definition_locations(&state, &rust_path, 3, 0).expect("response should have locations");

    assert_eq!(locations.len(), 1, "expected one matching feature step");
    let loc = locations.first().expect("at least one location");
    assert!(
        loc.uri.path().ends_with("test.feature"),
        "location should be in feature file"
    );
    assert_eq!(loc.range.start.line, 2, "step is on line 2 (0-indexed)");
}

#[test]
fn definition_returns_multiple_locations_for_multiple_matches() {
    let (_dir, rust_path, state) = DefinitionTestScenario::new()
        .with_feature(
            "feature1.feature",
            concat!(
                "Feature: first\n",
                "  Scenario: s1\n",
                "    Given a common step\n",
            ),
        )
        .with_feature(
            "feature2.feature",
            concat!(
                "Feature: second\n",
                "  Scenario: s2\n",
                "    Given a common step\n",
            ),
        )
        .with_rust_steps(concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"a common step\")]\n",
            "fn a_common_step() {}\n",
        ))
        .build();

    let locations =
        get_definition_locations(&state, &rust_path, 3, 0).expect("response should have locations");

    assert_eq!(locations.len(), 2, "expected two matching feature steps");
}

#[test]
fn definition_respects_keyword_matching() {
    let (_dir, rust_path, state) = DefinitionTestScenario::new()
        .with_feature(
            "test.feature",
            concat!(
                "Feature: test\n",
                "  Scenario: example\n",
                "    Given a step\n",
                "    When a step\n",
                "    Then a step\n",
            ),
        )
        .with_rust_steps(concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"a step\")]\n",
            "fn given_step() {}\n",
        ))
        .build();

    let locations =
        get_definition_locations(&state, &rust_path, 3, 0).expect("response should have locations");

    // Should only match the Given step, not the When or Then steps
    assert_eq!(
        locations.len(),
        1,
        "expected only one matching feature step (Given)"
    );
    let loc = locations.first().expect("at least one location");
    assert_eq!(loc.range.start.line, 2, "should match Given on line 2");
}

#[test]
fn definition_resolves_a_bullet_and_ignores_a_given_decoy() {
    let (_dir, rust_path, state) = DefinitionTestScenario::new()
        .with_feature(
            "test.feature",
            concat!(
                "Feature: test\n",
                "  Scenario: decoy\n",
                "    Given a wildcard step\n",
                "  Scenario: wildcard\n",
                "    When an action occurs\n",
                "    * a wildcard step\n",
            ),
        )
        .with_rust_steps(concat!(
            "use rstest_bdd_macros::when;\n",
            "\n",
            "#[when(\"a wildcard step\")]\n",
            "fn a_wildcard_step() {}\n",
        ))
        .build();

    let locations =
        get_definition_locations(&state, &rust_path, 3, 0).expect("response should have locations");

    assert_eq!(
        locations.len(),
        1,
        "only the bullet continued from When should match the When definition",
    );
    let loc = locations.first().expect("at least one location");
    assert_eq!(
        loc.range.start.line, 5,
        "the bullet at line 5 must be found, not the Given decoy at line 2",
    );
}

#[test]
fn definition_matches_parameterized_patterns() {
    let (_dir, rust_path, state) = DefinitionTestScenario::new()
        .with_feature(
            "test.feature",
            concat!(
                "Feature: test\n",
                "  Scenario: example\n",
                "    Given I have 5 items\n",
                "    Given I have 10 items\n",
            ),
        )
        .with_rust_steps(concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"I have {count:u32} items\")]\n",
            "fn have_items(count: u32) {}\n",
        ))
        .build();

    let locations =
        get_definition_locations(&state, &rust_path, 3, 0).expect("response should have locations");

    // Should match both parameterized steps
    assert_eq!(locations.len(), 2, "expected two matching feature steps");
}

/// Definition lookups must use the source captured at index time.
///
/// Removing the file after indexing would make any disk re-read fail, so the
/// surviving locations prove the handler answered from `FeatureFileIndex`.
#[test]
fn definition_uses_cached_source_after_feature_file_is_removed() {
    let (dir, rust_path, state) = DefinitionTestScenario::new()
        .with_feature(
            "test.feature",
            concat!(
                "Feature: test\n",
                "  Scenario: example\n",
                "    Given a cached step\n",
            ),
        )
        .with_rust_steps(concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"a cached step\")]\n",
            "fn a_cached_step() {}\n",
        ))
        .build();

    let indexed_locations = get_definition_locations(&state, &rust_path, 3, 0)
        .expect("definition response before removing the feature file");
    assert!(
        !indexed_locations.is_empty(),
        "expected indexed feature locations before removing the file"
    );

    let feature_path = dir.path().join("test.feature");
    std::fs::remove_file(&feature_path).expect("remove the indexed feature file");

    let locations_after_removal = get_definition_locations(&state, &rust_path, 3, 0)
        .expect("definition response after removing the feature file");

    assert_eq!(
        locations_after_removal, indexed_locations,
        "definition locations must come from the indexed source, not disk"
    );
}

#[test]
fn definition_returns_none_for_non_rust_file() {
    let dir = TempDir::new().expect("temp dir");

    let feature_path = dir.path().join("test.feature");
    std::fs::write(&feature_path, "Feature: test\n").expect("write feature file");

    let state = ServerState::new(ServerConfig::default());

    // Request definition on a feature file (not Rust)
    let feature_uri = Url::from_file_path(&feature_path).expect("feature URI");
    let params = make_params(feature_uri, 0, 0);

    let response = handle_definition(&state, &params).expect("definition response");
    assert!(response.is_none(), "should return None for non-Rust files");
}

#[test]
fn definition_returns_none_when_no_step_at_position() {
    let dir = TempDir::new().expect("temp dir");

    // Create Rust file with a step definition
    let rust_path = dir.path().join("steps.rs");
    std::fs::write(
        &rust_path,
        concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"a step\")]\n",
            "fn a_step() {}\n",
            "\n",
            "fn not_a_step() {}\n",
        ),
    )
    .expect("write rust file");

    let mut state = ServerState::new(ServerConfig::default());
    index_file(&mut state, &rust_path);

    // Request definition at a non-step function line
    let rust_uri = Url::from_file_path(&rust_path).expect("rust URI");
    let params = make_params(rust_uri, 5, 0); // "fn not_a_step() {}"

    let response = handle_definition(&state, &params).expect("definition response");
    assert!(
        response.is_none(),
        "should return None when not on a step function"
    );
}
