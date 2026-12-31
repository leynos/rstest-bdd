//! Property tests for DocString protocol ranges against the original source.
//!
//! The language server converts a located block's byte span to UTF-16 protocol
//! coordinates through the cached line index of the same snapshot. These tests
//! hold the block span and its protocol range to the source text the index was
//! built from, including non-ASCII prefixes and CRLF line endings.

use proptest::prelude::*;

use crate::{handlers::util::span_to_lsp_range, indexing::index_feature_source};

/// The generated parts of a one-step feature fixture.
struct Features {
    /// Step value before the keyword-less `step` word.
    prefix: String,
    /// The DocString fence.
    fence: String,
    /// Optional annotation token after the fence.
    token: Option<String>,
    /// The DocString body.
    body: String,
    /// The line ending used throughout the feature.
    ending: String,
}

/// Build a one-step feature whose DocString follows the fixture's parts.
///
/// Returns the source and the byte range of the block: from the start of the
/// opening line's indentation through the closing fence (excluding its line
/// ending). The range is derived from the generated parts, not from the
/// indexed span, so the assertions cannot be satisfied by a span that merely
/// round-trips through the line index.
fn feature(parts: &Features) -> (String, std::ops::Range<usize>) {
    let Features {
        prefix,
        fence,
        token,
        body,
        ending,
    } = parts;
    let open_line = format!("      {fence}{}{ending}", token.as_deref().unwrap_or(""));
    let before =
        format!("Feature: demo{ending}  Scenario: s{ending}    Given {prefix}step{ending}");
    let close_line = format!("      {fence}");
    let body_line = format!("      {body}{ending}");
    let block_start = before.len();
    let block_end = block_start + open_line.len() + body_line.len() + close_line.len();
    let source = format!("{before}{open_line}{body_line}{close_line}{ending}");
    (source, block_start..block_end)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// The reported protocol range covers exactly the original snapshot's
    /// block bytes and never the closing line's newline.
    #[test]
    fn protocol_range_matches_the_original_snapshot(
        prefix in "[A-Za-z0-9éüß漢字 ]{0,8}",
        fence in prop::sample::select(vec!["\"\"\"", "```"]),
        token in prop::option::of("[A-Za-z0-9][A-Za-z0-9.+_/-]{0,6}"),
        body in "[A-Za-z0-9éüß漢字_.,:-]{0,10}",
        ending in prop::sample::select(vec!["\n", "\r\n"]),
    ) {
        let parts = Features {
            prefix,
            fence: fence.to_owned(),
            token,
            body,
            ending: ending.to_owned(),
        };
        let (source, expected_block) = feature(&parts);
        let index = index_feature_source("props.feature".into(), &source)
            .expect("the generated feature indexes");
        let step = index.steps.first().expect("the step is indexed");
        let doc = step.docstring.as_ref().expect("the DocString is indexed");
        let snapshot = index.source();
        prop_assert_eq!(
            snapshot,
            source.as_str(),
            "a source that already ends with a newline is kept verbatim"
        );
        let block = snapshot
            .get(doc.span.start..doc.span.end)
            .expect("the reported span is inside the snapshot");
        let expected_text = snapshot
            .get(expected_block.clone())
            .expect("the generated block range is in the snapshot");
        prop_assert_eq!(
            block,
            expected_text,
            "the indexed span covers the generated opener through the closing fence"
        );
        prop_assert!(
            block.starts_with(&format!("      {fence}")),
            "the block begins with the indented opener: {block:?}"
        );
        prop_assert!(
            block.ends_with(&format!("      {fence}")),
            "the block ends with the indented closing fence: {block:?}"
        );
        prop_assert!(
            !block.ends_with('\n'),
            "the block excludes the closing line's newline: {block:?}"
        );
        let expected_range = span_to_lsp_range(
            index.line_index(),
            gherkin::Span {
                start: expected_block.start,
                end: expected_block.end,
            },
        );
        let range = span_to_lsp_range(index.line_index(), doc.span);
        prop_assert_eq!(
            range,
            expected_range,
            "the protocol range is the conversion of the generated block"
        );
        let opener_line_start = snapshot
            .get(..expected_block.start)
            .expect("the block start is in bounds")
            .rfind('\n')
            .map_or(0, |index| index + 1);
        prop_assert_eq!(
            opener_line_start,
            expected_block.start,
            "the expected block starts at the beginning of its line"
        );
        let closer_line = format!("      {fence}");
        let closer_line_start = expected_block.end - closer_line.len();
        let end_line = snapshot
            .get(..closer_line_start)
            .expect("the closer line is in the snapshot")
            .matches('\n')
            .count();
        let expected_end_line = u32::try_from(end_line).expect("line count fits in u32");
        prop_assert_eq!(range.end.line, expected_end_line);
        prop_assert_eq!(range.start.character, 0u32);
        let expected_end_character =
            u32::try_from(closer_line.len()).expect("the closing line fits in u32");
        prop_assert_eq!(range.end.character, expected_end_character);
    }
}
