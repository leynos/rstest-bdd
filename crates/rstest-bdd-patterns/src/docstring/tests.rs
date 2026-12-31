//! Unit tests for the bounded DocString source utility.
//!
//! These pin the byte ranges the macros and the language server both rely on:
//! opener, closer, content, block, indentation, suffix and annotation, the
//! legacy annotation grammar, same-line forms with the content on the opener
//! line, and the refusal to scan outside the supplied range.

use std::ops::Range;

use rstest::rstest;

use super::{DocStringScanError, Fence, LocatedDocString, locate};

/// Byte offset of the line after the fixture's step directive line.
fn step_line_end(source: &str) -> Option<usize> {
    let step = source.find("Given ")?;
    source.get(step..)?.find('\n').map(|index| step + index + 1)
}

/// Borrow `range` out of `source`.
fn slice<'a>(source: &'a str, range: &Range<usize>) -> Option<&'a str> { source.get(range.clone()) }

/// Locate the DocString in a one-step feature whose search range is the whole
/// source from the step line onward.
fn locate_one_step(source: &str) -> LocatedDocString {
    let Some(start) = step_line_end(source) else {
        panic!("the fixture needs a step line: {source:?}");
    };
    match locate(source, start..source.len()) {
        Ok(Some(location)) => location,
        Ok(None) => panic!("the fixture has no DocString: {source:?}"),
        Err(error) => panic!("the fixture should locate: {error}; {source:?}"),
    }
}

const FEATURE: &str = concat!(
    "Feature: f\n",
    "  Scenario: s\n",
    "    Given a step\n",
    "      \"\"\"json\n",
    "      body\n",
    "      \"\"\"\n",
);

#[test]
fn locates_multiline_quoted_block_and_annotation() {
    let location = locate_one_step(FEATURE);
    assert_eq!(location.fence, Fence::Quotes, "the fence family is quotes");
    assert!(!location.is_same_line, "the body starts on its own line");
    assert_eq!(
        location.annotation_text(FEATURE),
        Some("json"),
        "the opening suffix is the annotation"
    );
    assert_eq!(
        slice(FEATURE, &location.block),
        Some("      \"\"\"json\n      body\n      \"\"\""),
        "the block spans the opening line through the closing fence"
    );
    assert_eq!(
        slice(FEATURE, &location.content),
        Some("      body\n"),
        "the content runs from the end of the opener line to the start of the closing line"
    );
    assert_eq!(
        slice(FEATURE, &location.indent),
        Some("      "),
        "the indentation precedes the opener"
    );
}

#[rstest]
#[case::json("json")]
#[case::mime("application/vnd.api+json")]
#[case::parameterized("application/json; charset=utf-8")]
#[case::padded(" json ")]
#[case::parameter_padded(" application/json ; charset=utf-8 ")]
fn recognizes_the_documented_annotation_forms(#[case] suffix: &str) {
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
        panic!("the suffix {suffix:?} must be recognized as an annotation");
    };
    assert_eq!(
        location.annotation_text(&source),
        Some(suffix.trim()),
        "the annotation and its parameters are recognized without padding"
    );
    assert_eq!(
        annotation.end - annotation.start,
        suffix.trim().len(),
        "the deletion range starts after the leading padding"
    );
    let rewritten = location.rewrite(&source).expect("an annotation is removed");
    let expected = source.replacen(suffix.trim(), "", 1);
    assert_eq!(
        rewritten, expected,
        "only the annotation token and its parameters are removed"
    );
}

#[rstest]
#[case::prose("not a token")]
#[case::punctuated("{\"inline\": true}")]
#[case::parameters_only("; charset=utf-8")]
#[case::leading_dash("-json")]
#[case::leading_slash("/a")]
fn keeps_out_of_grammar_suffixes(#[case] suffix: &str) {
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
    assert_eq!(
        location.annotation, None,
        "a suffix outside the token grammar is not an annotation"
    );
    assert_eq!(
        location.rewrite(&source),
        None,
        "nothing is rewritten when no annotation is recognized"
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
fn backtick_fence_closes_only_on_backticks() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      ```text\n",
        "      \"\"\"\n",
        "      body\n",
        "      ```\n",
    );
    let location = locate_one_step(source);
    assert_eq!(location.fence, Fence::Backticks, "backticks delimit");
    assert_eq!(
        location.annotation_text(source),
        Some("text"),
        "the suffix after the backtick fence is the annotation"
    );
    assert!(
        slice(source, &location.content).is_some_and(|text| text.contains("\"\"\"")),
        "a triple-quote line inside backticks is body text"
    );
}

#[rstest]
#[case::blank("\n")]
#[case::comment("      # note\n")]
#[case::crlf_comment("      # note\r\n")]
fn skips_permitted_trivia_before_the_opener(#[case] trivia: &str) {
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "{trivia}",
            "      \"\"\"json\n",
            "      body\n",
            "      \"\"\"\n",
        ),
        trivia = trivia
    );
    let location = locate_one_step(&source);
    assert_eq!(
        location.annotation_text(&source),
        Some("json"),
        "the opener is found after {trivia:?}"
    );
}

#[test]
fn never_recovers_a_later_steps_closing_fence() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      unclosed body\n",
        "    And another step\n",
        "      \"\"\"\n",
        "      other body\n",
        "      \"\"\"\n",
    );
    let step_start = source.find("Given a step").expect("first step");
    let step_line_end = slice(source, &(step_start..source.len()))
        .expect("the step start is in bounds")
        .find('\n')
        .map(|index| step_start + index + 1)
        .expect("step line ending");
    let next_step = source.find("And another step").expect("second step");
    let error = locate(source, step_line_end..next_step)
        .expect_err("the first step's range ends before any closing fence");
    assert_eq!(
        error,
        DocStringScanError::MissingClosingFence {
            opener: source.find("\"\"\"json").expect("opener"),
            fence: Fence::Quotes,
        },
        "a missing closer is reported against the opening fence"
    );
}

#[test]
fn rejects_a_statement_before_the_docstring() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "    And a stray step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let step_line_end = source.find("Given a step").expect("step");
    let step_line_end = slice(source, &(step_line_end..source.len()))
        .expect("the step line end is in bounds")
        .find('\n')
        .map(|index| step_line_end + index + 1)
        .expect("step line ending");
    let error = locate(source, step_line_end..source.len())
        .expect_err("a stray statement precedes the opener");
    assert!(
        matches!(error, DocStringScanError::UnexpectedStatement { .. }),
        "the stray line is reported as an unexpected statement: {error:?}"
    );
}

#[test]
fn crlf_rewrite_preserves_line_endings() {
    let source = concat!(
        "Feature: f\r\n",
        "  Scenario: s\r\n",
        "    Given a step\r\n",
        "      \"\"\"json\r\n",
        "      body\r\n",
        "      \"\"\"\r\n",
    );
    let location = locate_one_step(source);
    assert_eq!(
        location.annotation_text(source),
        Some("json"),
        "the annotation is recognized before a CRLF ending"
    );
    let rewritten = location.rewrite(source).expect("an annotation exists");
    assert!(
        rewritten.contains("      \"\"\"\r\n"),
        "the CRLF returns immediately after the fence: {rewritten:?}"
    );
    assert_eq!(
        rewritten,
        source.replace("\"\"\"json", "\"\"\""),
        "only the annotation bytes are removed"
    );
}

#[test]
fn rejects_invalid_and_inverted_ranges() {
    let source = FEATURE;
    let inverted_start = 20;
    let inverted_end = 10;
    let inverted = locate(source, inverted_start..inverted_end);
    assert!(
        matches!(inverted, Err(DocStringScanError::InvalidRange { .. })),
        "an inverted range is rejected: {inverted:?}"
    );
    let outside = locate(source, 0..source.len() + 1);
    assert!(
        matches!(outside, Err(DocStringScanError::InvalidRange { .. })),
        "a range past the source is rejected: {outside:?}"
    );
    let start_past = locate(source, source.len() + 1..source.len() + 2);
    assert!(
        matches!(start_past, Err(DocStringScanError::InvalidRange { .. })),
        "a start past the source is rejected: {start_past:?}"
    );
    // An end past the source is rejected without a separate upper bound in
    // the guard: the window lookup fails whether the resume step stays in the
    // source or returns the past-the-end offset.
    let unterminated = concat!("Feature: f\n", "  Scenario: s\n", "    Given a step");
    let directive_end = unterminated
        .find("Given a step")
        .expect("the directive is present");
    let inside_directive = directive_end + "Given a ".len();
    let search_end = unterminated.len() + 1;
    let end_past = locate(unterminated, inside_directive..search_end);
    assert_eq!(
        end_past,
        Err(DocStringScanError::InvalidRange {
            start: inside_directive,
            end: search_end,
        }),
        "an end past the source with an in-bounds start is an invalid range"
    );
}

#[test]
fn non_ascii_before_the_opener_keeps_byte_ranges() {
    let source = concat!(
        "Feature: café ☕\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      corps\n",
        "      \"\"\"\n",
    );
    let location = locate_one_step(source);
    assert_eq!(
        location.annotation_text(source),
        Some("json"),
        "multibyte characters before the opener do not shift the annotation"
    );
    assert_eq!(
        slice(source, &location.opener),
        Some("\"\"\""),
        "the opener range covers exactly the fence run"
    );
}

#[test]
fn a_range_starting_inside_the_directive_line_resumes_at_the_next_line() {
    let directive = FEATURE
        .find("Given a step")
        .expect("the directive is present");
    // Start mid-directive, where the rest of the line holds real text, so
    // skipping the remainder of the line is load-bearing: without the resume
    // the scanner would read "step" as an unexpected statement.
    let inside_directive = directive + "Given a ".len();
    let location = locate(FEATURE, inside_directive..FEATURE.len())
        .expect("scan succeeds")
        .expect("a DocString is present");
    assert_eq!(
        location.annotation_text(FEATURE),
        Some("json"),
        "the directive line is skipped, not rejected as a statement"
    );
}

#[rstest]
#[case::unexpected(
    DocStringScanError::UnexpectedStatement { offset: 17 },
    "unexpected statement at byte 17 before a DocString",
)]
#[case::missing_quotes(
    DocStringScanError::MissingClosingFence { opener: 9, fence: Fence::Quotes },
    "DocString opened with \"\"\" at byte 9 has no closing fence in its range",
)]
#[case::missing_backticks(
    DocStringScanError::MissingClosingFence { opener: 9, fence: Fence::Backticks },
    "DocString opened with ``` at byte 9 has no closing fence in its range",
)]
#[case::invalid_range(
    DocStringScanError::InvalidRange { start: 20, end: 10 },
    "invalid DocString scan range 20..10",
)]
fn scan_error_display_names_the_problem(#[case] error: DocStringScanError, #[case] expected: &str) {
    assert_eq!(
        error.to_string(),
        expected,
        "the error message states the failure"
    );
}
