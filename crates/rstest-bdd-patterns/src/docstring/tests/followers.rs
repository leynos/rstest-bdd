//! Closing fences followed on the same line by another step or a table.
//!
//! The pinned parser's `nl_eof()` consumes spaces or tabs without requiring a
//! newline, so the following AST element can begin on the closing line. The
//! locator must report the block through the fence and its separating space,
//! ending exactly where that follower starts.

use gherkin::{Feature, GherkinEnv};
use rstest::rstest;

use super::{
    super::{DocStringScanError, Fence, locate, step_searches},
    closing::feature_with,
    slice,
    step_line_end,
};

/// The first step's AST-derived search range and its DocString location.
fn locate_first_step(source: &str) -> (std::ops::Range<usize>, super::super::LocatedDocString) {
    let feature = Feature::parse(source, GherkinEnv::default()).expect("fixture parses");
    let searches = step_searches(&feature, source.len());
    let first = searches.first().expect("the first step has a search range");
    let location = locate(source, first.search.clone())
        .expect("the bounded scan succeeds")
        .expect("the first step carries a DocString");
    (first.search.clone(), location)
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_same_line_closer_may_precede_another_step(#[case] family: Fence) {
    let fence = family.as_str();
    // The parser's `nl_eof()` consumes the separating space without a newline,
    // so the next step begins on the closing line and the AST search ends at
    // the next step's keyword.
    let source = feature_with(
        &format!("      {fence}json\n"),
        &format!("      body{fence} And another step\n"),
    );
    let feature = Feature::parse(&source, GherkinEnv::default()).expect("fixture parses");
    let scenario = feature.scenarios.first().expect("scenario");
    assert_eq!(
        scenario
            .steps
            .first()
            .and_then(|step| step.docstring.clone()),
        Some("json\n      body".to_owned()),
        "the pinned parser closes the body at the same-line fence"
    );
    assert_eq!(
        scenario.steps.get(1).map(|step| step.value.as_str()),
        Some("another step"),
        "the following step starts on the closing line"
    );
    let (search, location) = locate_first_step(&source);
    assert_eq!(location.fence, family, "the fence family is preserved");
    assert_eq!(
        slice(&source, &location.content),
        Some("json\n      body"),
        "the content is the raw body between the fence runs"
    );
    let fence_start = source.find(&format!("body{fence}")).expect("body line") + "body".len();
    assert_eq!(
        location.closer,
        fence_start..fence_start + fence.len(),
        "the closer is the first fence run after the body text"
    );
    let expected_end = source.find("And another step").expect("next step");
    assert_eq!(
        search.end, expected_end,
        "the AST search ends where the next step begins"
    );
    let expected_block = format!("      {fence}json\n      body{fence} ");
    assert_eq!(
        slice(&source, &location.block),
        Some(expected_block.as_str()),
        "the block ends at the range end where the next step begins"
    );
    assert_eq!(
        location.annotation_text(&source),
        Some("json"),
        "the multiline opener suffix is still the annotation"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn an_own_line_closer_may_precede_another_step(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(
        &format!("      {fence}json\n"),
        &format!("      body\n      {fence} And another step\n"),
    );
    let feature = Feature::parse(&source, GherkinEnv::default()).expect("fixture parses");
    let scenario = feature.scenarios.first().expect("scenario");
    assert_eq!(
        scenario
            .steps
            .first()
            .and_then(|step| step.docstring.clone()),
        Some("json\n      body\n".to_owned()),
        "the pinned parser closes the body before the comment-free tail"
    );
    assert_eq!(
        scenario.steps.get(1).map(|step| step.value.as_str()),
        Some("another step"),
        "the following step starts on the closing line"
    );
    let (_, location) = locate_first_step(&source);
    assert_eq!(
        slice(&source, &location.content),
        Some("json\n      body\n      "),
        "the content stops at the closing fence"
    );
    let expected_block = format!("      {fence}json\n      body\n      {fence} ");
    assert_eq!(
        slice(&source, &location.block),
        Some(expected_block.as_str()),
        "the block ends at the next step's keyword"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn a_same_line_closer_may_precede_a_table(#[case] family: Fence) {
    let fence = family.as_str();
    let source = feature_with(
        &format!("      {fence}json\n"),
        &format!("      body{fence} | a |\n"),
    );
    let feature = Feature::parse(source.as_str(), GherkinEnv::default()).expect("fixture parses");
    let scenario = feature.scenarios.first().expect("scenario");
    let step = scenario.steps.first().expect("step");
    assert_eq!(
        step.docstring.clone(),
        Some("json\n      body".to_owned()),
        "the pinned parser closes the body at the same-line fence"
    );
    assert_eq!(
        step.table.as_ref().map_or(0, |table| table.rows.len()),
        1,
        "the table starts on the closing line"
    );
    let (_, location) = locate_first_step(&source);
    let table_start = source.find("| a |").expect("table start");
    let expected_block = format!("      {fence}json\n      body{fence} ");
    assert_eq!(
        slice(&source, &location.block),
        Some(expected_block.as_str()),
        "the block ends at the table start"
    );
    assert!(
        location.block.end <= table_start,
        "the block never overlaps the attached table: {:?} vs {table_start}",
        location.block
    );
}

#[test]
fn a_range_ending_mid_closing_line_reports_a_missing_fence() {
    // The closer is followed by spaces and a `#` comment on its line. A range
    // that ends directly after the fence, or inside the comment, has no
    // complete closing line and reports a missing fence without reading the
    // comment's hash or line ending outside the range.
    let source = feature_with("      \"\"\"\n", "      body\n      \"\"\" # end\n");
    let start = step_line_end(&source).expect("step line ends");
    let hash = source.find('#').expect("comment hash");
    let closer_end = source.find("body\n").expect("body") + "body\n      ".len() + "\"\"\"".len();
    for limit in [closer_end, hash + 1, hash + 2] {
        let located = locate(&source, start..limit);
        assert!(
            matches!(located, Err(DocStringScanError::MissingClosingFence { .. })),
            "a range ending at byte {limit} cannot close the block: {located:?}"
        );
    }
}

#[test]
fn a_range_ending_before_the_comment_hash_does_not_read_it() {
    // Two sources share every byte inside the range and differ only after its
    // end: one has a comment on the closing line, the other a following step.
    // The bounded scan must return the same location for both, with the block
    // ending at the range end, proving it never inspects the byte at the
    // limit.
    let prefix = feature_with("      \"\"\"\n", "      body\n      \"\"\"");
    let hash = prefix.len().saturating_add(1);
    let with_comment = format!("{prefix} # end\n");
    let with_step = format!("{prefix} And another\n");
    assert_eq!(
        with_comment.get(..hash),
        with_step.get(..hash),
        "precondition: both fixtures agree up to the limit"
    );
    let start = step_line_end(&with_comment).expect("step line ends");
    let commented = locate(&with_comment, start..hash)
        .expect("the range ending at the separating space scans")
        .expect("the closing fence is complete inside the range");
    let stepped = locate(&with_step, start..hash)
        .expect("the twin range scans")
        .expect("the closing fence is complete inside the range");
    assert_eq!(
        commented, stepped,
        "the result depends only on bytes inside the range"
    );
    assert_eq!(
        commented.block.end, hash,
        "the block ends at the range end, before the unseen hash"
    );
    assert_eq!(
        slice(&with_comment, &commented.content),
        Some("\n      body\n      "),
        "the content stops at the closing fence"
    );
}

#[rstest]
#[case::quotes(Fence::Quotes)]
#[case::backticks(Fence::Backticks)]
fn the_parser_rejects_trailing_text_after_each_closing_shape(#[case] family: Fence) {
    let fence = family.as_str();
    for body in ["body", ""] {
        for trailing in ["x", " trailing", "\ttext"] {
            let source = feature_with(
                &format!("      {fence}json\n"),
                &format!("      {body}{fence}{trailing}\n      {fence}\n"),
            );
            let parsed = Feature::parse(&source, GherkinEnv::default());
            assert!(
                parsed.is_err(),
                "the parser rejects {body:?}{fence}{trailing:?} even though the                  same body closes cleanly at a line end or source end: source={source:?}"
            );
        }
    }
}
