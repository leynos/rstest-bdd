//! Span coverage for `DocString` arguments that Gherkin comment rules affect.
//!
//! A delimiter inside a body comment does not close the argument, and a
//! closing fence may carry a trailing `#` comment. These cases pin that the
//! server's indexed span follows the same comment rule as the parser.

use super::*;

#[test]
fn docstring_span_ignores_delimiters_inside_body_comments() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("comments.feature");
    let feature = concat!(
        "Feature: comments\n",
        "  Scenario: s\n",
        "    Given a message\n",
        "      \"\"\"json\n",
        "      # \"\"\"\n",
        "      payload\n",
        "      \"\"\"\n",
    );
    let index = index_feature(&path, feature);

    let step = index.steps.first().expect("expected indexed step");
    let doc = step.docstring.as_ref().expect("doc string present");
    let doc_text = feature
        .get(doc.span.start..doc.span.end)
        .expect("doc span should be valid for source");
    assert!(
        doc_text.contains("payload"),
        "a commented delimiter must not end the indexed span: {doc_text:?}"
    );
    assert!(
        doc_text.ends_with("\"\"\""),
        "the indexed span must end at the real closing fence: {doc_text:?}"
    );
}

#[test]
fn docstring_span_accepts_a_closing_fence_with_a_trailing_comment() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("trailing-comment.feature");
    let feature = concat!(
        "Feature: comments\n",
        "  Scenario: s\n",
        "    Given a message\n",
        "      ```\n",
        "      body\n",
        "      ``` # end\n",
    );
    let index = index_feature(&path, feature);

    let step = index.steps.first().expect("expected indexed step");
    let doc = step.docstring.as_ref().expect("doc string present");
    let doc_text = feature
        .get(doc.span.start..doc.span.end)
        .expect("doc span should be valid for source");
    assert_eq!(
        doc_text, "      ```\n      body\n      ``` # end",
        "the span covers the closing line's body, including its trailing comment"
    );
}
