//! Behavioural tests for the shared Gherkin DocString source locator.
//!
//! These cases pin the pure source-recognition contract used by both the
//! procedural macros and the language server: both fence kinds, opaque opening
//! annotations, inline DocStrings, relative indentation, CRLF, UTF-8, missing
//! final newlines, and the rule that a bounded range never lends an attachment
//! to an adjacent step or container.

#![expect(clippy::expect_used, reason = "tests assert the located DocString")]

use proptest::prelude::*;
use rstest::rstest;
use rstest_bdd_patterns::docstring::{DocStringFence, find_doc_string};

/// Locate the single DocString in `source`, skipping directive lines.
fn locate(source: &str) -> rstest_bdd_patterns::docstring::SourceDocString {
    let fence = source
        .find("\"\"\"")
        .into_iter()
        .chain(source.find("```"))
        .min()
        .expect("the fixture should contain a fence");
    let line_start = source[..fence].rfind('\n').map_or(0, |offset| offset + 1);
    find_doc_string(source, line_start..source.len()).expect("a DocString fence should be found")
}

/// Range from the start of the line following the last `\n` before `marker`.
fn range_after_line_containing(source: &str, marker: &str) -> std::ops::Range<usize> {
    let marker_start = source.find(marker).expect("marker should exist in the fixture");
    let line_start = source[..marker_start]
        .rfind('\n')
        .map_or(0, |offset| offset + 1);
    let next_line = source[line_start..]
        .find('\n')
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

    assert_eq!(doc.fence(), fence, "the opening fence kind should be reported");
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
    assert_eq!(doc.indent(), "      ", "the opening line indentation is preserved");
    assert!(!doc.is_inline(), "a multiline DocString is not inline");
    assert_eq!(
        &source[doc.opening()],
        delimiter,
        "the opening range covers the fence characters only"
    );
    assert_eq!(
        &source[doc.closing()],
        delimiter,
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

    assert_eq!(doc.fence(), fence, "the inline fence kind should be reported");
    assert!(doc.is_inline(), "a DocString closed on its opening line is inline");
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
#[case("\"\"\"", "" , None)]
#[case("```", "   ", None)]
#[case("\"\"\"", " json ", Some("json"))]
#[case("```", "custom label  ", Some("custom label"))]
fn feature_source_treats_only_non_blank_multiline_suffix_as_annotation(
    #[case] delimiter: &str,
    #[case] suffix: &str,
    #[case] expected: Option<&str>,
) {
    let source = format!(
        "      {delimiter}{suffix}\n      json\n      {{\"id\": 7}}\n      {delimiter}\n"
    );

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
    assert_eq!(doc.annotation(), None, "an inline argument has no annotation");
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

    assert_eq!(doc.annotation(), Some("json"), "the CRLF/LF suffix should be trimmed");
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

    assert_eq!(doc.annotation(), Some("application/json"), "annotation is intact");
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

    assert_eq!(doc.annotation(), Some("json"), "annotation follows the trivia");
    assert_eq!(doc.body_source(source), Some("\n      {\"id\": 7}\n      "), "body is located");
    assert!(
        source[..doc.complete().start].ends_with("# separator comment\n"),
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
    let range_start = source
        .find("Given no attachment")
        .expect("step exists");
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn feature_source_ranges_stay_inside_the_bounded_range(
        prefix in "[a-zA-Z0-9 é日]{0,12}",
        indent in " {0,6}",
        delimiter in prop_oneof![Just("\"\"\""), Just("```")],
        annotation in prop_oneof![Just(String::new()), "[a-z/; ]{0,16}"],
        body in "[a-zA-Z0-9 {},\\n]{0,24}",
        newline in prop_oneof![Just("\n"), Just("\r\n")],
        suffix in "[a-zA-Z ]{0,20}",
    ) {
        let source = format!(
            "{prefix}{newline}    When a step{newline}{indent}{delimiter}{annotation}{newline}{indent}{body}{newline}{indent}{delimiter}{newline}{suffix}"
        );
        let range_start =
            prefix.len() + newline.len() + "    When a step".len() + newline.len();
        let range = range_start..source.len();
        let Some(doc) = find_doc_string(&source, range.clone()) else {
            // An annotation or body line containing the fence text is not a valid opener.
            prop_assert!(
                annotation.contains(delimiter) || body.contains(delimiter),
                "only fence-like content may make the fixture unlocatable: {source:?}"
            );
            return Ok(());
        };
        let opening = doc.opening();
        let body_range = doc.body();
        let closing = doc.closing();
        let complete = doc.complete();
        prop_assert!(range.start <= opening.start && opening.end <= body_range.start);
        prop_assert!(body_range.end <= closing.start && closing.end <= range.end);
        prop_assert_eq!(complete.start, opening.start - indent.len());
        prop_assert_eq!(complete.end, closing.end);
        prop_assert_eq!(&source[opening.clone()], delimiter);
        prop_assert_eq!(&source[closing.clone()], delimiter);
        prop_assert!(
            doc.annotation().is_none_or(|value| !value.is_empty() && value == value.trim()),
            "reported annotations are trimmed and non-empty"
        );
    }
}
