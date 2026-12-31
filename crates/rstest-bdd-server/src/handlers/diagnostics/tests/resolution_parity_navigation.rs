//! Editor all-match navigation checks on the shared resolution fixture.
//!
//! `textDocument/implementation` deliberately returns every regex match in
//! the selected scope rather than resolving to one winner, so a tie, a
//! lower-ranked regex match, or a duplicate global spelling remains
//! navigable even where runtime selection would refuse or choose.

use super::resolution_parity::{EXACT_STEP, MISSING_STEP, TIE_STEP, TYPED_STEP, indexed_fixture};
use crate::{
    handlers::handle_implementation,
    lsp::{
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
    let feature_index = state.feature_index(feature_path).expect("feature index");
    let step = feature_index
        .steps
        .iter()
        .find(|step| step.text == text)
        .expect("fixture step");
    crate::handlers::util::span_to_lsp_range(feature_index.line_index(), step.span).start
}

fn implementation_uris(
    state: &crate::server::ServerState,
    uri: Url,
    position: Position,
) -> Vec<String> {
    let response = handle_implementation(state, &navigation_params(uri, position))
        .expect("implementation request succeeds");
    match response {
        Some(GotoImplementationResponse::Array(locations)) => locations
            .into_iter()
            .map(|location| location.uri.to_string())
            .collect(),
        Some(GotoImplementationResponse::Scalar(location)) => vec![location.uri.to_string()],
        None => Vec::new(),
        Some(GotoImplementationResponse::Link(_)) => {
            panic!("fixture expects array or scalar navigation response")
        }
    }
}

#[test]
fn implementation_navigation_returns_every_regex_match() {
    let fixture = indexed_fixture();
    let Ok(uri) = Url::from_file_path(&fixture.feature_path) else {
        panic!("feature path is not a file URI");
    };
    let count = |text: &str| {
        let position = step_position(&fixture.state, &fixture.feature_path, text);
        implementation_uris(&fixture.state, uri.clone(), position).len()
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
}

#[test]
fn implementation_navigation_keeps_global_tie_matches() {
    let fixture = indexed_fixture();
    let Ok(uri) = Url::from_file_path(&fixture.global_tie_feature) else {
        panic!("tie feature path is not a file URI");
    };
    let feature_index = fixture
        .state
        .feature_index(&fixture.global_tie_feature)
        .expect("tie feature index");
    let step = feature_index.steps.first().expect("tie feature step");
    let position =
        crate::handlers::util::span_to_lsp_range(feature_index.line_index(), step.span).start;
    let uris = implementation_uris(&fixture.state, uri, position);
    assert_eq!(
        uris.len(),
        2,
        "both global definitions remain navigable: {uris:?}"
    );
    assert!(
        uris.iter().all(|rendered| {
            Url::parse(rendered)
                .ok()
                .and_then(|parsed| parsed.to_file_path().ok())
                .is_some_and(|path| path == fixture.global_tie_rust)
        }),
        "navigation locations must point at the tie fixture source"
    );
}
