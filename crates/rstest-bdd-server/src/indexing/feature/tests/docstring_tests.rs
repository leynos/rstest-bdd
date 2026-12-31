//! Tests for server DocString span location through the shared locator.
//!
//! These pin the block coverage the language server reports and the
//! independence of adjacent steps' DocStrings, so a span cannot reach a later
//! step's closing fence.

use rstest::rstest;
use tempfile::TempDir;

use crate::indexing::{FeatureFileIndex, index_feature_source};

/// Index a feature source for the span assertions.
fn index_feature(path: &std::path::Path, source: &str) -> FeatureFileIndex {
    match index_feature_source(path.to_path_buf(), source) {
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
    let index = index_feature(&path, feature);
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
    let index = index_feature(&path, feature);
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
