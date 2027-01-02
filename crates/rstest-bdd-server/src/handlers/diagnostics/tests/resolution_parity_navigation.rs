//! Editor all-match navigation checks on the shared resolution fixture.
//!
//! `textDocument/implementation` deliberately returns every regex match in
//! the selected scope rather than resolving to one winner, so a tie, a
//! lower-ranked regex match, or a duplicate global spelling remains
//! navigable even where runtime selection would refuse or choose.

use rstest::rstest;

use super::resolution_parity_fixture::{
    DOCSTRING_STEP,
    EXACT_STEP,
    FixtureResult,
    IndexedFixture,
    MISMATCH_STEP,
    MISSING_STEP,
    RAW_EXACT_STEP,
    TABLE_STEP,
    TIE_STEP,
    TYPED_STEP,
    indexed_fixture,
};
use crate::{
    handlers::handle_implementation,
    lsp::{
        Location,
        PartialResultParams,
        Position,
        TextDocumentIdentifier,
        TextDocumentPositionParams,
        Url,
        WorkDoneProgressParams,
        request::{GotoImplementationParams, GotoImplementationResponse},
    },
};

fn navigation_params(uri: Url, position: Position) -> GotoImplementationParams {
    GotoImplementationParams {
        text_document_position_params: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri },
            position,
        },
        work_done_progress_params: WorkDoneProgressParams::default(),
        partial_result_params: PartialResultParams::default(),
    }
}

fn step_position(
    state: &crate::server::ServerState,
    feature_path: &std::path::Path,
    text: &str,
) -> Position {
    let Some(feature_index) = state.feature_index(feature_path) else {
        panic!("fixture feature {feature_path:?} must be indexed");
    };
    let Some(step) = feature_index.steps.iter().find(|step| step.text == text) else {
        panic!("fixture feature must contain the step {text:?}");
    };
    crate::handlers::util::span_to_lsp_range(feature_index.line_index(), step.span).start
}

/// Return every implementation location as a `(path, start line)` pair.
fn implementation_locations(
    state: &crate::server::ServerState,
    uri: Url,
    position: Position,
) -> Vec<(std::path::PathBuf, u32)> {
    let response = match handle_implementation(state, &navigation_params(uri, position)) {
        Ok(response) => response,
        Err(error) => panic!("implementation request must succeed: {error}"),
    };
    let locations: Vec<Location> = match response {
        Some(GotoImplementationResponse::Array(locations)) => locations,
        Some(GotoImplementationResponse::Scalar(location)) => vec![location],
        None => Vec::new(),
        Some(GotoImplementationResponse::Link(_)) => {
            panic!("fixture expects array or scalar navigation response")
        }
    };
    locations
        .into_iter()
        .map(|location| {
            let Ok(path) = location.uri.to_file_path() else {
                panic!("navigation URI must be a file path: {}", location.uri);
            };
            (path, location.range.start.line)
        })
        .collect()
}

#[rstest]
fn implementation_navigation_returns_every_regex_match(
    indexed_fixture: FixtureResult<IndexedFixture>,
) -> FixtureResult<()> {
    let fixture = indexed_fixture?;
    let Ok(uri) = Url::from_file_path(&fixture.feature_path) else {
        panic!("feature path is not a file URI");
    };
    let count = |text: &str| {
        let position = step_position(&fixture.state, &fixture.feature_path, text);
        implementation_locations(&fixture.state, uri.clone(), position).len()
    };
    let located = |text: &str| {
        let position = step_position(&fixture.state, &fixture.feature_path, text);
        let mut found = implementation_locations(&fixture.state, uri.clone(), position);
        found.sort_unstable();
        found
    };
    assert_eq!(
        count(TIE_STEP),
        2,
        "both tied regex matches must remain navigable"
    );
    assert_eq!(
        count(TYPED_STEP),
        2,
        "the typed and generic regex matches must both remain navigable"
    );
    assert_eq!(
        count(EXACT_STEP),
        2,
        "the exact definition and the generic regex match both remain navigable"
    );
    assert_eq!(
        count(MISSING_STEP),
        0,
        "a missing phrase has no implementation location"
    );
    let expected_locations = |lines: &[u32]| {
        let mut expected: Vec<_> = lines
            .iter()
            .map(|line| (fixture.rust_path.clone(), *line))
            .collect();
        expected.sort_unstable();
        expected
    };
    assert_eq!(
        located(RAW_EXACT_STEP),
        expected_locations(&[9]),
        "navigation keeps regex matches, so only the generic catch-all matches \
         the raw-exact text and the exact pattern whose regex rejects it is \
         not a navigation target"
    );
    assert_eq!(
        located(TABLE_STEP),
        expected_locations(&[9, 15, 17]),
        "table navigation must return the generic, typed and generic catch-all definitions"
    );
    assert_eq!(
        located(DOCSTRING_STEP),
        expected_locations(&[9, 19, 21]),
        "docstring navigation must return the generic, typed and generic catch-all definitions"
    );
    assert_eq!(
        located(MISMATCH_STEP),
        expected_locations(&[9, 23, 25]),
        "mismatch navigation must return the generic, typed and catch-all definitions"
    );
    Ok(())
}

#[rstest]
fn implementation_navigation_keeps_global_tie_matches(
    indexed_fixture: FixtureResult<IndexedFixture>,
) -> FixtureResult<()> {
    let fixture = indexed_fixture?;
    let Ok(uri) = Url::from_file_path(&fixture.global_tie_feature) else {
        panic!("tie feature path is not a file URI");
    };
    let Some(feature_index) = fixture.state.feature_index(&fixture.global_tie_feature) else {
        panic!("tie feature must be indexed");
    };
    let Some(step) = feature_index.steps.first() else {
        panic!("tie feature must contain a step");
    };
    let position =
        crate::handlers::util::span_to_lsp_range(feature_index.line_index(), step.span).start;
    let mut expected = vec![
        (fixture.global_tie_rust.clone(), 1),
        (fixture.global_tie_rust.clone(), 3),
    ];
    expected.sort_unstable();
    let located = implementation_locations(&fixture.state, uri, position);
    assert_eq!(
        located, expected,
        "both distinct global definitions must remain navigable"
    );
    Ok(())
}
