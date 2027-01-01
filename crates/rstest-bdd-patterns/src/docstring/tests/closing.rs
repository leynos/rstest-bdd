//! Closing-fence rules agreed with the pinned Gherkin parser.
//!
//! The scanner's closing rule mirrors `gherkin` 0.16: the first matching fence
//! after the opener closes the block, provided the rest of its line holds only
//! spaces, tabs, an optional `#` comment and a line ending (or the source
//! end, where the parser appends a final LF). Each shape here is checked
//! against the real parser for both fence families.

use gherkin::{Feature, GherkinEnv};
use rstest::rstest;

use super::{
    super::{DocStringScanError, Fence, locate},
    locate_one_step,
    slice,
    step_line_end,
};

/// The DocString the pinned parser attaches to the fixture's first step.
pub(super) fn parsed_docstring(source: &str) -> Option<String> {
    let feature = Feature::parse(source, GherkinEnv::default()).ok()?;
    let scenario = feature.scenarios.first()?;
    let step = scenario.steps.first()?;
    step.docstring.clone()
}

/// Build a one-step feature with `opener` on the step's next line and the
/// given trailing source appended verbatim.
pub(super) fn feature_with(opener: &str, tail: &str) -> String {
    format!("Feature: f\n  Scenario: s\n    Given a step\n{opener}{tail}")
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_closing_fence_after_body_text_closes_the_block(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(
        &format!("      {fence}text\n"),
        &format!("      body{fence}\n    And another\n"),
    );
    assert_eq!(
        parsed_docstring(&source),
        Some("text\n      body".to_owned()),
        "the pinned parser closes the body at the fence after the text"
    );
    let location = locate_one_step(&source);
    assert_eq!(location.fence, family, "the fence family is preserved");
    assert_eq!(
        slice(&source, &location.closer),
        Some(fence),
        "the closer is the fence run that followed the body text"
    );
    assert_eq!(
        slice(&source, &location.content),
        Some("text\n      body"),
        "the content is the raw body between the fence runs"
    );
    let expected = format!("      {fence}text\n      body{fence}");
    assert_eq!(
        slice(&source, &location.block),
        Some(expected.as_str()),
        "the block ends at the end of the line holding the closing fence"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_closing_fence_may_be_followed_by_a_comment(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(
        &format!("      {fence}text\n"),
        &format!("      body\n      {fence} # end\n"),
    );
    assert_eq!(
        parsed_docstring(&source),
        Some("text\n      body\n".to_owned()),
        "the pinned parser accepts a comment after the closing fence"
    );
    let location = locate_one_step(&source);
    assert_eq!(location.fence, family, "the fence family is preserved");
    assert_eq!(
        slice(&source, &location.content),
        Some("text\n      body\n      "),
        "the content stops at the closing fence, before the comment"
    );
    let expected = format!("      {fence}text\n      body\n      {fence} # end");
    assert_eq!(
        slice(&source, &location.block),
        Some(expected.as_str()),
        "the block includes the closing line's trailing comment"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_same_line_closing_fence_may_be_followed_by_a_comment(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(&format!("      {fence}json{fence} # note\n"), "");
    assert_eq!(
        parsed_docstring(&source),
        Some("json".to_owned()),
        "the pinned parser accepts a same-line close followed by a comment"
    );
    let location = locate_one_step(&source);
    assert!(location.is_same_line, "the closer lies on the opener line");
    assert_eq!(
        location.annotation, None,
        "same-line text is body content, even before a comment"
    );
    assert_eq!(
        slice(&source, &location.content),
        Some("json"),
        "the content is the text between the fence runs"
    );
    let expected = format!("      {fence}json{fence} # note");
    assert_eq!(
        slice(&source, &location.block),
        Some(expected.as_str()),
        "the block includes the trailing comment on the opener line"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_closing_fence_at_the_source_end_without_a_newline(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(&format!("      {fence}\n"), &format!("      body{fence}"));
    assert_eq!(
        parsed_docstring(&source),
        Some("\nbody".to_owned()),
        "the parser's appended final LF completes the line ending"
    );
    let location = locate_one_step(&source);
    assert_eq!(
        slice(&source, &location.content),
        Some("\n      body"),
        "the content stays inside the source"
    );
    let with_comment = feature_with(
        &format!("      {fence}\n"),
        &format!("      body\n      {fence} # end"),
    );
    assert_eq!(
        parsed_docstring(&with_comment),
        Some("\nbody\n".to_owned()),
        "a trailing comment at the source end is accepted"
    );
    let commented = locate_one_step(&with_comment);
    let expected = format!("      {fence}\n      body\n      {fence} # end");
    assert_eq!(
        slice(&with_comment, &commented.block),
        Some(expected.as_str()),
        "the block ends at the source end"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_closing_fence_with_trailing_text_is_rejected(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(
        &format!("      {fence}text\n"),
        &format!("      body{fence} trailing\n      {fence}\n"),
    );
    assert_eq!(
        parsed_docstring(&source),
        None,
        "the pinned parser rejects the DocString rather than skipping to the later fence"
    );
    let first = source
        .find(&format!("body{fence}"))
        .expect("the body line is present")
        + "body".len();
    let start = step_line_end(&source).expect("the step line ends");
    assert_eq!(
        locate(&source, start..source.len()),
        Err(DocStringScanError::InvalidClosingFence {
            offset: first,
            fence: family,
        }),
        "the scanner reports the first fence candidate as invalid"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_comment_line_does_not_close_the_block(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(
        &format!("      {fence}\n"),
        &format!("      # {fence}\n      tail\n      {fence}\n"),
    );
    let expected_doc = format!("\n# {fence}\ntail\n");
    assert_eq!(
        parsed_docstring(&source),
        Some(expected_doc),
        "the fence inside a comment line is body text for the parser"
    );
    let location = locate_one_step(&source);
    let expected_content = format!("\n      # {fence}\n      tail\n      ");
    assert_eq!(
        slice(&source, &location.content),
        Some(expected_content.as_str()),
        "the scanner keeps the comment line and its fence in the content"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_closing_fence_at_the_next_lines_start_is_not_same_line(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(&format!("      {fence}json\n"), &format!("{fence}\n"));
    assert_eq!(
        parsed_docstring(&source),
        Some("json\n".to_owned()),
        "the pinned parser accepts a column-zero closer on the line after the opener"
    );
    let location = locate_one_step(&source);
    assert!(
        !location.is_same_line,
        "a closer at the start of the next line is not on the opener line"
    );
    assert_eq!(
        location.annotation_text(&source),
        Some("json"),
        "the opener suffix is still recognized as an annotation"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_closing_fence_survives_crlf_line_endings(#[case] family: Fence) {
    let fence = family.as_str();
    let source = format!(
        "Feature: f\r\n  Scenario: s\r\n    Given a step\r\n      {fence}text\r\n      body\r\n      {fence} # end\r\n"
    );
    assert_eq!(
        parsed_docstring(&source),
        Some("text\n      body\n".to_owned()),
        "the parser accepts the CRLF block"
    );
    let location = locate_one_step(&source);
    let expected = format!("      {fence}text\r\n      body\r\n      {fence} # end");
    assert_eq!(
        slice(&source, &location.block),
        Some(expected.as_str()),
        "CRLF is excluded from the block while the trailing comment is kept"
    );
}
