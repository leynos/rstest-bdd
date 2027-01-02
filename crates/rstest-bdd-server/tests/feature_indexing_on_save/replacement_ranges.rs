//! Replacement-revision range tests for feature saves.
//!
//! Each test saves a replacement revision through the real `didSave` path and
//! resolves UTF-16 positions and step, Examples-column and `DocString` ranges
//! against the retained revision.

use rstest::rstest;
use rstest_bdd_server::{
    handlers::{
        handle_did_save_text_document,
        handle_implementation,
        util::{position_to_byte_offset, span_to_lsp_range},
    },
    indexing::{FeatureFileIndex, IndexedStep},
    lsp::{
        DidSaveTextDocumentParams,
        PartialResultParams,
        Position,
        Range,
        TextDocumentPositionParams,
        WorkDoneProgressParams,
        request::{GotoImplementationParams, GotoImplementationResponse},
    },
};

use super::*;

/// Save `text` as the feature at `path` through the save notification.
fn save_supplied_text(state: &mut ServerState, path: &Path, text: &str) {
    save_feature(state, path, None, Some(text.to_owned()));
}

/// Return the cached index for `path`, failing if none is installed.
fn cached_index(state: &ServerState, path: &Path) -> FeatureFileIndex {
    let Some(index) = state.feature_index(path).cloned() else {
        panic!("expected a cached index for {}", path.display());
    };
    index
}

/// Return the first indexed step, failing if the feature has none.
fn first_step(index: &FeatureFileIndex) -> &IndexedStep {
    let Some(step) = index.steps.first() else {
        panic!("expected the feature to contain an indexed step");
    };
    step
}

/// Return the slice addressed by the byte span, failing if out of bounds.
fn span_text(source: &str, span: gherkin::Span) -> &str {
    let Some(text) = source.get(span.start..span.end) else {
        panic!("the span must address the retained source");
    };
    text
}

/// Assert the replacement step's UTF-16 range and selected text.
fn assert_replacement_step_ranges(index: &FeatureFileIndex) {
    let step = first_step(index);
    assert_eq!(
        first_step_range(index),
        Range::new(Position::new(2, 4), Position::new(2, 21)),
        "the replacement step must span the keyword's UTF-16 column through the non-BMP emoji"
    );
    assert_eq!(
        span_text(index.source(), step.span),
        "Given café \u{1f9ea} <x>",
        "the replacement step span must select the replacement step text"
    );
}

/// Assert the replacement docstring range excludes the closing delimiter's CR.
fn assert_replacement_docstring_range(index: &FeatureFileIndex) {
    let step = first_step(index);
    let Some(docstring) = step.docstring.as_ref() else {
        panic!("the replacement step must retain its docstring");
    };
    assert_eq!(
        span_to_lsp_range(index.line_index(), docstring.span),
        Range::new(Position::new(3, 0), Position::new(5, 9)),
        "the docstring range must cover the delimiter lines without the CR before LF"
    );
    assert!(
        span_text(index.source(), docstring.span).contains("body 😀"),
        "the docstring span must cover the replacement body"
    );
}

/// Assert the second Examples header's UTF-16 range and selected text.
fn assert_replacement_examples_column_range(index: &FeatureFileIndex) {
    let Some(column) = index.example_columns.last() else {
        panic!("the replacement outline must index its Examples columns");
    };
    assert_eq!(
        column.name, "note😀",
        "the replacement Examples header must be indexed"
    );
    assert_eq!(
        span_to_lsp_range(index.line_index(), column.span),
        Range::new(Position::new(7, 12), Position::new(7, 18)),
        "the header cell range must count the emoji as two UTF-16 code units"
    );
    assert_eq!(
        span_text(index.source(), column.span),
        "note😀",
        "the Examples column span must select the header cell from the replacement"
    );
}

#[rstest]
fn save_path_replacement_resolves_utf16_step_examples_and_docstring_ranges(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("replacement.feature");
    // The first revision has a short ASCII outline, so any range reused from
    // it lands on different columns than the replacement's UTF-16 ranges.
    let original = concat!(
        "Feature: outline\n",
        "  Scenario Outline: s\n",
        "    Given alpha\n",
        "    Examples:\n",
        "      | a |\n",
        "      | x |\n",
    );
    save_supplied_text(&mut state_for_workspace, &path, original);
    let first = cached_index(&state_for_workspace, &path);

    // CRLF line endings and a missing final LF: the synthetic terminal LF is
    // the only byte beyond the authored text, and every span must still
    // resolve against the retained normalized revision.
    let revised = concat!(
        "Feature: outline\r\n",
        "  Scenario Outline: s\r\n",
        "    Given café \u{1f9ea} <x>\r\n",
        "      \"\"\"\r\n",
        "      body 😀\r\n",
        "      \"\"\"\r\n",
        "    Examples:\r\n",
        "      | x | note😀 |\r\n",
        "      | y | text   |",
    );
    save_supplied_text(&mut state_for_workspace, &path, revised);

    let second = cached_index(&state_for_workspace, &path);
    assert_eq!(
        second.source(),
        format!("{revised}\n"),
        "the retained revision must append the missing LF exactly once"
    );
    assert_ne!(
        first.source(),
        second.source(),
        "the save must replace the retained source"
    );

    assert_replacement_step_ranges(&second);
    assert_replacement_docstring_range(&second);
    assert_replacement_examples_column_range(&second);
}

#[rstest]
fn save_path_replacement_positions_resolve_against_replacement_revision(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("positions.feature");
    let original = concat!("Feature: positions\n", "  Scenario: s\n", "    Given a\n");
    save_supplied_text(&mut state_for_workspace, &path, original);
    let revised = concat!(
        "Feature: positions\n",
        "  Scenario: s\n",
        "    Given café \u{1f9ea} step",
    );
    save_supplied_text(&mut state_for_workspace, &path, revised);

    let index = cached_index(&state_for_workspace, &path);
    let step_range = first_step_range(&index);
    assert_eq!(
        step_range.end,
        Position::new(2, 22),
        "the replacement step end counts the missing LF and the non-BMP emoji"
    );
    let word_position = Position::new(2, 18);
    let byte_offset = position_to_byte_offset(&index, word_position);
    assert!(
        index
            .source()
            .get(byte_offset..)
            .is_some_and(|tail| tail.starts_with("step")),
        "the UTF-16 position must address `step` in the replacement source"
    );
}

/// Register a Rust step implementation matching the feature step.
fn register_message_step(state: &mut ServerState, workspace_root: &TempDir) {
    let step_path = workspace_root.path().join("steps.rs");
    if let Err(error) = write_capability_file(
        &step_path,
        concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"a message\")]\n",
            "fn a_message() {}\n",
        )
        .as_bytes(),
    ) {
        panic!("write rust step fixture: {error}");
    }
    let Ok(uri) = Url::from_file_path(&step_path) else {
        panic!("step path must convert to URI: {}", step_path.display());
    };
    handle_did_save_text_document(
        state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: None,
        },
    );
}

/// Build a goto-implementation request at `position` in `path`.
fn implementation_params(path: &Path, position: Position) -> GotoImplementationParams {
    let Ok(uri) = Url::from_file_path(path) else {
        panic!("feature path must convert to URI: {}", path.display());
    };
    GotoImplementationParams {
        text_document_position_params: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri },
            position,
        },
        work_done_progress_params: WorkDoneProgressParams::default(),
        partial_result_params: PartialResultParams::default(),
    }
}

/// Return whether a navigation response carries at least one location.
fn has_navigation_target(response: Option<&GotoImplementationResponse>) -> bool {
    matches!(
        response,
        Some(GotoImplementationResponse::Array(locations)) if !locations.is_empty()
    )
}

#[rstest]
fn oversized_replacement_cannot_navigate_via_old_spans(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    register_message_step(&mut state_for_workspace, &workspace_root);
    let path = workspace_root.path().join("navigate.feature");
    let original = concat!(
        "Feature: navigate\n",
        "  Scenario: s\n",
        "    Given a message\n",
    );
    save_supplied_text(&mut state_for_workspace, &path, original);
    let first = cached_index(&state_for_workspace, &path);
    let old_range = first_step_range(&first);
    let before = handle_implementation(
        &state_for_workspace,
        &implementation_params(&path, old_range.start),
    )
    .expect("implementation navigation must not error");
    assert!(
        has_navigation_target(before.as_ref()),
        "navigation at the step span must resolve before the oversized save: {before:?}"
    );

    let oversized = format!("Feature: large\n{}", "x".repeat(1024 * 1024 + 1));
    save_supplied_text(&mut state_for_workspace, &path, &oversized);

    assert!(
        state_for_workspace.feature_index(&path).is_none(),
        "an oversized replacement must drop the stale feature index"
    );
    let response = handle_implementation(
        &state_for_workspace,
        &implementation_params(&path, old_range.start),
    )
    .expect("implementation navigation must not error");
    assert!(
        response.is_none(),
        "navigation at the old span must fail after an oversized replacement: {response:?}"
    );
}
