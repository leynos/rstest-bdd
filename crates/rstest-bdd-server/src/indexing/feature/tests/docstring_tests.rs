//! Tests for server DocString span location through the shared locator.
//!
//! These pin the block coverage the language server reports and the
//! independence of adjacent steps' blocks, so a span cannot reach a later
//! step's closing fence.

use gherkin::{GherkinEnv, Step};
use rstest::rstest;
use tempfile::TempDir;

use super::{FeatureSource, index_steps_for_container};
use crate::{
    config::ServerConfig,
    discovery::WorkspaceInfo,
    handlers::handle_did_save_text_document,
    indexing::{
        FeatureFileIndex,
        FeatureIndexError,
        index_feature_source,
        index_feature_source_owned,
    },
    lsp::{DidSaveTextDocumentParams, TextDocumentIdentifier, Url},
    server::ServerState,
};

/// A feature source borrowed from a test fixture.
#[derive(Clone, Copy)]
struct Source<'a>(&'a str);

/// Index a feature source for the span assertions.
fn index_feature(path: &std::path::Path, source: Source<'_>) -> FeatureFileIndex {
    match index_feature_source(path.to_path_buf(), source.0) {
        Ok(index) => index,
        Err(error) => panic!("index feature source: {error}"),
    }
}

#[rstest]
fn docstring_block_span_excludes_the_closing_line_newline() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("block.feature");
    let feature = concat!(
        "Feature: demo\n",
        "  Scenario: s\n",
        "    Given a message\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
        "    And another\n",
    );
    let index = index_feature(&path, Source(feature));
    let step = index.steps.first().expect("expected the given step");
    let doc = step.docstring.as_ref().expect("doc string present");
    let opener_line = feature.find("      \"\"\"json").expect("opener line");
    let closer_line_start = feature.find("      \"\"\"\n    And").expect("closer line");
    let closer_line_end = closer_line_start + "      \"\"\"".len();
    assert_eq!(
        (doc.span.start, doc.span.end),
        (opener_line, closer_line_end),
        "the block span covers the opener line through the closer fence, excluding the newline"
    );
    assert_eq!(
        doc.value, "json\n      body\n",
        concat!(
            "the indexed value remains the raw gherkin-parsed value: the annotation ",
            "text is kept and sits at column zero, so dedent keeps the body indentation"
        )
    );
}

#[rstest]
fn adjacent_docstrings_are_located_independently() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("adjacent.feature");
    let feature = concat!(
        "Feature: demo\n",
        "  Scenario: s\n",
        "    Given first\n",
        "      \"\"\"\n",
        "      one\n",
        "      \"\"\"\n",
        "    And second\n",
        "      ```\n",
        "      two\n",
        "      ```\n",
    );
    let index = index_feature(&path, Source(feature));
    let first = index.steps.first().expect("first step");
    let second = index.steps.get(1).expect("second step");
    let first_span = first.docstring.as_ref().expect("first docstring").span;
    let second_span = second.docstring.as_ref().expect("second docstring").span;
    let second_directive = feature.find("And second").expect("second directive");
    assert!(
        first_span.end <= second_directive,
        "the first block must end before the second step's directive: {first_span:?}"
    );
    assert!(
        second_span.start >= second_directive,
        "the second block must start at or after its own directive: {second_span:?}"
    );
}

#[rstest]
#[case::after_body("      \"\"\"\n      body\"\"\"\n")]
#[case::commented_closer("      \"\"\"\n      body\n      \"\"\" # end\n")]
#[case::same_line_comment("      \"\"\"json\"\"\" # note\n")]
fn server_reports_blocks_for_parser_accepted_closing_shapes(#[case] docstring: &str) {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("closing.feature");
    let feature = format!("Feature: demo\n  Scenario: s\n    Given a message\n{docstring}");
    let index = index_feature(&path, Source(&feature));
    let step = index.steps.first().expect("expected the given step");
    let doc = step.docstring.as_ref().expect("doc string present");
    let block_start = feature.find("      \"\"\"").expect("opener line");
    let block_end = feature.trim_end_matches('\n').len();
    assert_eq!(
        (doc.span.start, doc.span.end),
        (block_start, block_end),
        "the block spans the opener line through the closing line's body, including a trailing comment"
    );
}

#[rstest]
#[case::next_step(
    "      \"\"\"json\n      body\"\"\" And another step\n",
    "And another step",
    2
)]
#[case::table("      \"\"\"json\n      body\"\"\" | a |\n", "| a |", 1)]
fn server_bounds_a_block_at_a_same_line_follower(
    #[case] docstring: &str,
    #[case] follower: &str,
    #[case] step_count: usize,
) {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("follower.feature");
    let feature = format!("Feature: demo\n  Scenario: s\n    Given a message\n{docstring}");
    assert!(
        gherkin::Feature::parse(&feature, GherkinEnv::default()).is_ok(),
        "precondition: the pinned parser accepts the same-line follower"
    );
    let index = index_feature(&path, Source(&feature));
    assert_eq!(
        index.steps.len(),
        step_count,
        "the follower is parsed as its own step or table"
    );
    let step = index.steps.first().expect("expected the given step");
    let doc = step.docstring.as_ref().expect("doc string present");
    let block_start = feature.find("      \"\"\"").expect("opener line");
    let follower_start = feature.find(follower).expect("follower start");
    assert_eq!(
        (doc.span.start, doc.span.end),
        (block_start, follower_start),
        "the block ends where the same-line follower begins, never overlapping it"
    );
    assert_eq!(
        index.source().get(doc.span.start..doc.span.end),
        feature.get(block_start..follower_start),
        "the reported span slices the normalized snapshot"
    );
}

#[test]
fn a_docstring_outside_its_step_range_is_not_recovered() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given first\n",
        "      \"\"\"\n",
        "      body\n",
        "      \"\"\"\n",
        "    And second\n",
    );
    let feature = gherkin::Feature::parse(source, GherkinEnv::default()).expect("fixture parses");
    let scenario = feature.scenarios.first().expect("scenario present");
    let mut steps: Vec<Step> = scenario.steps.clone();
    let Some(second) = steps.get_mut(1) else {
        panic!("the second step must exist");
    };
    second.docstring = Some("body".to_owned());
    let second_span = second.span;
    let mut last_primary = None;
    let error = index_steps_for_container(
        FeatureSource::new(source),
        &steps,
        scenario.span.end,
        &mut last_primary,
    )
    .expect_err("the second step has no opener in its own range");
    assert!(
        matches!(error, FeatureIndexError::DocstringSpanNotFound(span) if span == second_span),
        "the missing opener is reported against the second step: {error:?}"
    );
}

#[test]
fn an_invalid_closing_fence_is_not_skipped_for_a_later_fence() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      body\"\"\" trailing\n",
        "      \"\"\"\n",
    );
    assert!(
        gherkin::Feature::parse(source, GherkinEnv::default()).is_err(),
        "precondition: the parser rejects trailing text after the first fence"
    );
    let feature = gherkin::Feature::parse(
        "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"\n      body\n      \"\"\"\n",
        GherkinEnv::default(),
    )
    .expect("parse the shape probe");
    let steps = feature
        .scenarios
        .first()
        .map(|scenario| scenario.steps.clone())
        .expect("the probe scenario is present");
    let mut last_primary = None;
    let error = index_steps_for_container(
        FeatureSource::new(source),
        &steps,
        source.len(),
        &mut last_primary,
    )
    .expect_err("the first fence candidate is invalid and must not be skipped");
    assert!(
        matches!(error, FeatureIndexError::DocstringSpanNotFound(_)),
        "the server reports a span failure rather than locating the later fence: {error:?}"
    );
}

/// The block span's text in a server state's index for `path`, when the
/// index, the first step's DocString and its span are all present.
fn indexed_block(state: &ServerState, path: &std::path::Path) -> Option<String> {
    let index = state.feature_index(path)?;
    let span = index
        .steps
        .first()?
        .docstring
        .as_ref()
        .map(|doc| doc.span)?;
    index.source().get(span.start..span.end).map(str::to_owned)
}

/// Save `text` for `uri` into `state`.
fn save_document(state: &mut ServerState, uri: &Url, text: &str) {
    handle_did_save_text_document(
        state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            text: Some(text.to_owned()),
        },
    );
}

/// A server state rooted at `root`, or the workspace configuration error.
fn state_for(root: &std::path::Path) -> Result<ServerState, crate::error::ServerError> {
    let mut state = ServerState::new(ServerConfig::default());
    state.set_workspace_info(WorkspaceInfo {
        root: root.to_path_buf(),
        packages: Vec::new(),
    })?;
    Ok(state)
}

#[test]
fn saved_document_text_supersedes_the_previous_snapshot() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("editor.feature");
    let before = concat!(
        "Feature: demo\n",
        "  Scenario: s\n",
        "    Given a message\n",
        "      \"\"\"\n",
        "      one\n",
        "      \"\"\"\n",
    );
    let after = concat!(
        "Feature: demo\n",
        "  Scenario: s\n",
        "    Given a message\n",
        "      \"\"\"json\n",
        "      one\n",
        "      two\"\"\"\n",
    );
    let mut state = state_for(dir.path()).expect("configure the workspace root");
    let uri = Url::from_file_path(&path).expect("feature URI");
    save_document(&mut state, &uri, before);
    let first_source = state
        .feature_index(&path)
        .expect("first index")
        .source()
        .to_owned();
    let first_text = indexed_block(&state, &path).expect("the first block is indexed");
    assert_eq!(
        first_text, "      \"\"\"\n      one\n      \"\"\"",
        "the first snapshot's span covers the bare block"
    );
    save_document(&mut state, &uri, after);
    let second_source = state
        .feature_index(&path)
        .expect("second index")
        .source()
        .to_owned();
    let second_text = indexed_block(&state, &path).expect("the refreshed block is indexed");
    assert_eq!(
        second_source, after,
        "the replacement snapshot is the saved document text"
    );
    assert_eq!(
        second_text, "      \"\"\"json\n      one\n      two\"\"\"",
        "the refreshed span covers the new block through the fence after body text"
    );
    assert_ne!(
        first_source, second_source,
        "the refreshed index carries the replaced snapshot"
    );
    assert_ne!(
        first_text, second_text,
        "the refreshed span covers the new block, not the stale one"
    );
}

#[test]
fn owned_indexing_keeps_the_snapshot_it_parsed() {
    let path = std::path::PathBuf::from("owned.feature");
    let source =
        "Feature: demo\n  Scenario: s\n    Given a step\n      \"\"\"\n      body\n      \"\"\"";
    let index = index_feature_source_owned(path, source.to_owned())
        .expect("the source without a final newline indexes");
    assert_eq!(
        index.source(),
        format!("{source}\n"),
        "the snapshot is the normalized owned buffer the spans refer to"
    );
    let step = index.steps.first().expect("the step is indexed");
    let doc = step.docstring.as_ref().expect("the docstring is indexed");
    assert_eq!(
        index.source().get(doc.span.start..doc.span.end),
        Some("      \"\"\"\n      body\n      \"\"\""),
        "the span addresses the same snapshot the index owns"
    );
}
