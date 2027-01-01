//! Annotation and inline-form tests for the bounded DocString source utility.
//!
//! These pin the opaque annotation contract: any non-blank multiline opening
//! suffix is the trimmed annotation, blank suffixes carry none, inline forms
//! close on the opener line, and relative indentation survives in the content.

use rstest::rstest;

use super::{FEATURE, locate_one_step, slice};

#[rstest]
#[case::prose("not a token")]
#[case::punctuated("{\"inline\": true}")]
#[case::parameters_only("; charset=utf-8")]
#[case::leading_dash("-json")]
#[case::leading_slash("/a")]
#[case::custom_label("custom label  ")]
#[case::padded("  application/problem+json  ")]
fn treats_any_non_blank_suffix_as_an_opaque_annotation(#[case] suffix: &str) {
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"",
            "{suffix}\n",
            "      body\n",
            "      \"\"\"\n",
        ),
        suffix = suffix
    );
    let location = locate_one_step(&source);
    let Some(annotation) = location.annotation.clone() else {
        panic!("the non-blank suffix {suffix:?} must be recognized as an annotation");
    };
    assert_eq!(
        location.annotation_text(&source),
        Some(suffix.trim()),
        "the annotation is the trimmed suffix, preserved verbatim"
    );
    assert_eq!(
        slice(&source, &annotation),
        Some(suffix.trim()),
        "the annotation range covers exactly the trimmed suffix"
    );
    assert_eq!(
        location.rewrite(&source),
        Some(source.replace(suffix.trim(), "")),
        "only the annotation bytes are removed"
    );
}

#[rstest]
#[case::empty("")]
#[case::spaces("   ")]
#[case::tabs("\t\t")]
fn treats_a_blank_multiline_suffix_as_no_annotation(#[case] suffix: &str) {
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"{suffix}\n",
            "      body\n",
            "      \"\"\"\n",
        ),
        suffix = suffix
    );
    let location = locate_one_step(&source);
    assert_eq!(
        location.annotation, None,
        "the blank suffix {suffix:?} must not carry an annotation"
    );
    assert_eq!(
        location.rewrite(&source),
        None,
        "nothing is removed when no annotation is recognized"
    );
}

#[rstest]
#[case("\"\"\"\"\"\"")]
#[case("``````")]
fn inline_six_delimiters_close_immediately_with_an_empty_body(#[case] line: &str) {
    let source = format!("Feature: f\n  Scenario: s\n    Given a step\n      {line}\n");
    let location = locate_one_step(&source);
    assert!(
        location.is_same_line,
        "the six delimiters close on the opener line"
    );
    assert_eq!(
        slice(&source, &location.content),
        Some(""),
        "the grammar closes the run immediately, leaving an empty body"
    );
    assert_eq!(
        location.annotation, None,
        "an inline DocString has no annotation"
    );
}

#[test]
fn relative_indentation_stays_in_the_content_after_an_opaque_annotation() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"custom label\n",
        "      {\n",
        "        \"id\": 7\n",
        "      }\n",
        "      \"\"\"\n",
    );
    let location = locate_one_step(source);
    assert_eq!(
        location.annotation_text(source),
        Some("custom label"),
        "the opaque label is the annotation"
    );
    assert_eq!(
        slice(source, &location.content),
        Some("custom label\n      {\n        \"id\": 7\n      }\n      "),
        "the raw content keeps the suffix and relative indentation"
    );
}

#[rstest]
#[case::word("hello")]
#[case::json("json")]
fn same_line_content_is_body_not_annotation(#[case] content: &str) {
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"{content}\"\"\"\n",
        ),
        content = content
    );
    let location = locate_one_step(&source);
    assert!(location.is_same_line, "the opener line also closes");
    assert_eq!(
        location.annotation, None,
        "same-line text is body content, never an annotation"
    );
    assert_eq!(
        slice(&source, &location.content),
        Some(content),
        "the content lies between the two fence runs"
    );
}

#[test]
fn deletion_reports_the_annotation_range() {
    let location = locate_one_step(FEATURE);
    let Some(deletion) = location.deletion() else {
        panic!("the json annotation must have a deletion range");
    };
    assert_eq!(
        slice(FEATURE, deletion),
        Some("json"),
        "the deletion range covers exactly the annotation text"
    );
    assert_eq!(
        location.annotation.as_ref(),
        Some(deletion),
        "the deletion is the recognized annotation range"
    );
}
