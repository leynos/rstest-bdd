//! Behavioural tests for the shared Gherkin `DocString` source locator.
//!
//! These cases pin the pure source-recognition contract used by both the
//! procedural macros and the language server: both fence kinds, opaque opening
//! annotations, inline `DocString`s, relative indentation, CRLF, UTF-8, missing
//! final newlines, and the rule that a bounded range never lends an attachment
//! to an adjacent step or container.

#![expect(clippy::expect_used, reason = "tests assert the located DocString")]

use rstest::rstest;
use rstest_bdd_patterns::docstring::{DocStringFence, find_doc_string};

/// Locate the single `DocString` in `source`, skipping directive lines.
fn locate(source: &str) -> rstest_bdd_patterns::docstring::SourceDocString {
    let fence = source
        .find("\"\"\"")
        .into_iter()
        .chain(source.find("```"))
        .min()
        .expect("the fixture should contain a fence");
    let line_start = source
        .get(..fence)
        .and_then(|prefix| prefix.rfind('\n'))
        .map_or(0, |offset| offset + 1);
    find_doc_string(source, line_start..source.len()).expect("a DocString fence should be found")
}

/// Range from the start of the line following the last `\n` before `marker`.
fn range_after_line_containing(source: &str, marker: &str) -> std::ops::Range<usize> {
    let marker_start = source
        .find(marker)
        .expect("marker should exist in the fixture");
    let line_start = source
        .get(..marker_start)
        .and_then(|prefix| prefix.rfind('\n'))
        .map_or(0, |offset| offset + 1);
    let next_line = source
        .get(line_start..)
        .and_then(|rest| rest.find('\n'))
        .map_or(source.len(), |offset| line_start + offset + 1);
    next_line..source.len()
}

#[rstest]
#[case("\"\"\"", DocStringFence::TripleQuotes)]
#[case("```", DocStringFence::Backticks)]
fn feature_source_recognizes_both_fence_kinds_with_annotations(
    #[case] delimiter: &str,
    #[case] fence: DocStringFence,
) {
    let source = format!(
        "      {delimiter}application/json; charset=utf-8\n      {{\"id\": 7}}\n      {delimiter}\n"
    );

    let doc = locate(&source);

    assert_eq!(
        doc.fence(),
        fence,
        "the opening fence kind should be reported"
    );
    assert_eq!(
        doc.annotation(),
        Some("application/json; charset=utf-8"),
        "the trimmed opening suffix is the opaque annotation"
    );
    assert_eq!(
        doc.body_source(&source),
        Some("\n      {\"id\": 7}\n      "),
        "the body range runs from the opening line end to the closing fence"
    );
    assert_eq!(
        doc.indent(),
        "      ",
        "the opening line indentation is preserved"
    );
    assert!(!doc.is_inline(), "a multiline DocString is not inline");
    assert_eq!(
        source.get(doc.opening()),
        Some(delimiter),
        "the opening range covers the fence characters only"
    );
    assert_eq!(
        source.get(doc.closing()),
        Some(delimiter),
        "the closing range covers the fence characters only"
    );
    assert_eq!(
        doc.complete(),
        0..source.trim_end_matches('\n').len(),
        "the complete range covers indentation through the closing fence"
    );
}

#[rstest]
#[case("\"\"\"", DocStringFence::TripleQuotes)]
#[case("```", DocStringFence::Backticks)]
fn feature_source_inline_docstring_treats_text_as_body(
    #[case] delimiter: &str,
    #[case] fence: DocStringFence,
) {
    let source = format!("    When a step\n      {delimiter}hello{delimiter}\n");

    let doc = locate(&source);

    assert_eq!(
        doc.fence(),
        fence,
        "the inline fence kind should be reported"
    );
    assert!(
        doc.is_inline(),
        "a DocString closed on its opening line is inline"
    );
    assert_eq!(doc.annotation(), None, "inline text is never an annotation");
    assert_eq!(
        doc.body_source(&source),
        Some("hello"),
        "the enclosed text is the body"
    );
    let body_len = "hello".len();
    assert_eq!(
        doc.closing(),
        doc.opening().end + body_len..doc.opening().end + body_len + delimiter.len(),
        "the closing fence follows the body immediately"
    );
}

#[rstest]
#[case("\"\"\"", "", None)]
#[case("```", "   ", None)]
#[case("\"\"\"", " json ", Some("json"))]
#[case("```", "custom label  ", Some("custom label"))]
fn feature_source_treats_only_non_blank_multiline_suffix_as_annotation(
    #[case] delimiter: &str,
    #[case] suffix: &str,
    #[case] expected: Option<&str>,
) {
    let source =
        format!("      {delimiter}{suffix}\n      json\n      {{\"id\": 7}}\n      {delimiter}\n");

    let doc = locate(&source);

    assert_eq!(
        doc.annotation(),
        expected,
        "the opening suffix should be trimmed or absent when blank"
    );
    assert_eq!(
        doc.body_source(&source),
        Some("\n      json\n      {\"id\": 7}\n      "),
        "a bare first body line resembling a label stays in the body"
    );
}

#[rstest]
#[case("      \"\"\"\n      \"\"\"\n", None)]
#[case("      \"\"\"\n      \"\"\"", None)]
#[case("      ```\n      ```\n", None)]
#[case("      \"\"\"   \n      \"\"\"\n", None)]
fn feature_source_handles_empty_and_blank_bodies(
    #[case] source: &str,
    #[case] expected_annotation: Option<&str>,
) {
    let doc = locate(source);

    assert_eq!(
        doc.annotation(),
        expected_annotation,
        "blank and empty opening suffixes carry no annotation"
    );
    assert_eq!(
        doc.body_source(source),
        Some("\n      "),
        "the raw body keeps the newline after the opener and closing indentation"
    );
}

#[test]
fn feature_source_inline_six_quotes_is_an_empty_body() {
    let source = "      \"\"\"\"\"\"\n";

    let doc = locate(source);

    assert!(doc.is_inline(), "six quotes close on the opening line");
    assert_eq!(
        doc.body_source(source),
        Some(""),
        "the gherkin grammar closes the run immediately, leaving an empty body"
    );
    assert_eq!(
        doc.annotation(),
        None,
        "an inline argument has no annotation"
    );
}

#[test]
fn feature_source_preserves_relative_indentation_after_annotation_removal() {
    let source = concat!(
        "    When the request arrives\n",
        "      \"\"\"application/json\n",
        "      {\n",
        "        \"id\": 7\n",
        "      }\n",
        "      \"\"\"\n",
    );
    let range = range_after_line_containing(source, "When the request");

    let doc = find_doc_string(source, range).expect("the fence should be found");

    assert_eq!(
        doc.body_source(source),
        Some("\n      {\n        \"id\": 7\n      }\n      "),
        "the raw body preserves the indentation that dedenting must observe"
    );
}

#[rstest]
#[case("\r\n")]
#[case("\n")]
fn feature_source_handles_crlf_and_lf_without_final_newline(#[case] newline: &str) {
    let source = [
        "Feature: payloads",
        "  Scenario: s",
        "    When a step",
        "      \"\"\"json",
        "      {\"id\": 7}",
        "      \"\"\"",
    ]
    .join(newline);

    let doc = locate(&source);

    assert_eq!(
        doc.annotation(),
        Some("json"),
        "the CRLF/LF suffix should be trimmed"
    );
    let expected = format!("{newline}      {{\"id\": 7}}{newline}      ");
    assert_eq!(
        doc.body_source(&source),
        Some(expected.as_str()),
        "line endings inside the body are preserved as written"
    );
    assert!(
        doc.complete().end <= source.len(),
        "the complete range never passes the source end"
    );
}

#[test]
fn feature_source_keeps_utf8_text_inside_byte_ranges() {
    let source = "    When a step\n      \"\"\"application/json\n      {\"name\": \"café 日本\"}\n      \"\"\"\n";

    let doc = locate(source);

    assert_eq!(
        doc.annotation(),
        Some("application/json"),
        "annotation is intact"
    );
    assert_eq!(
        doc.body_source(source),
        Some("\n      {\"name\": \"café 日本\"}\n      "),
        "multi-byte characters are sliced at valid boundaries"
    );
    assert!(
        source.is_char_boundary(doc.body().start) && source.is_char_boundary(doc.body().end),
        "body offsets are UTF-8 boundaries"
    );
}

#[test]
fn feature_source_skips_blank_and_comment_trivia_before_the_fence() {
    let source = concat!(
        "    When a step\n",
        "\n",
        "      # separator comment\n",
        "      \"\"\"json\n",
        "      {\"id\": 7}\n",
        "      \"\"\"\n",
    );
    let range = range_after_line_containing(source, "When a step");

    let doc = find_doc_string(source, range).expect("trivia before the fence is permitted");

    assert_eq!(
        doc.annotation(),
        Some("json"),
        "annotation follows the trivia"
    );
    assert_eq!(
        doc.body_source(source),
        Some("\n      {\"id\": 7}\n      "),
        "body is located"
    );
    assert!(
        source
            .get(..doc.complete().start)
            .is_some_and(|prefix| prefix.ends_with("# separator comment\n")),
        "the complete range starts at the fence line, after trivia"
    );
}

#[test]
fn feature_source_does_not_donate_attachment_to_an_adjacent_step() {
    let source = concat!(
        "    When the first step runs\n",
        "      \"\"\"json\n",
        "      {\"id\": 7}\n",
        "      \"\"\"\n",
        "    Then the second step runs\n",
    );
    let empty_step = "    Given an unannotated step\n";
    let adjacent = format!("{empty_step}{source}");
    let range = range_after_line_containing(&adjacent, "Given an unannotated");

    assert_eq!(
        find_doc_string(&adjacent, range),
        None,
        "a step without its own DocString must not borrow the next step's fence"
    );
}

#[test]
fn feature_source_does_not_cross_a_container_boundary() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: empty\n",
        "    Given no attachment\n",
        "\n",
        "  Rule: next\n",
        "    Background:\n",
        "      Given in rule background\n",
        "        \"\"\"json\n",
        "        []\n",
        "        \"\"\"\n",
    );
    let boundary = source.find("Rule: next").expect("rule marker exists");
    let range_start = source.find("Given no attachment").expect("step exists");
    let range = range_start..boundary;

    assert_eq!(
        find_doc_string(source, range),
        None,
        "a search bounded at the container boundary must not reach the Rule"
    );
}

#[test]
fn feature_source_reports_none_for_out_of_range_or_non_boundary_offsets() {
    let source = "      \"\"\"json\n      []\n      \"\"\"\n";

    assert_eq!(
        find_doc_string(source, 0..source.len() + 5),
        None,
        "a range past the end is rejected"
    );
    assert_eq!(
        find_doc_string(source, 0..1),
        None,
        "a range split inside UTF-8 or before the closing fence is rejected"
    );
    assert_eq!(
        find_doc_string(source, 8..source.len()),
        None,
        "a range starting inside the fence text is not a boundary"
    );
}

#[test]
fn feature_source_reports_none_for_unclosed_fence() {
    let source = "      \"\"\"json\n      []\n";

    assert_eq!(
        find_doc_string(source, 0..source.len()),
        None,
        "a multiline DocString without a closing fence is not located"
    );
}

#[path = "feature_source/properties.rs"]
mod properties;
