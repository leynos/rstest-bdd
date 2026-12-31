//! Property tests for DocString protocol ranges against the original source.
//!
//! The language server converts a located block's byte span to UTF-16 protocol
//! coordinates through the cached line index of the same snapshot. These tests
//! hold the block span and its protocol range to the source text the index was
//! built from, including non-ASCII prefixes and CRLF line endings.

use proptest::prelude::*;

use crate::{handlers::util::span_to_lsp_range, indexing::index_feature_source};

/// Build a one-step feature whose DocString follows `prefix` with `ending`.
fn feature(prefix: &str, fence: &str, token: Option<&str>, body: &str, ending: &str) -> String {
    format!(
        "Feature: demo{ending}  Scenario: s{ending}    Given {prefix}step{ending}      {fence}{}{ending}      {body}{ending}      {fence}{ending}",
        token.unwrap_or("")
    )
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
        let source = feature(&prefix, fence, token.as_deref(), &body, ending);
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
        prop_assert!(block.contains(fence), "the block contains its fence: {block:?}");
        prop_assert!(
            !block.ends_with('\n'),
            "the block excludes the closing line's newline: {block:?}"
        );
        prop_assert_eq!(block.lines().count(), block.matches('\n').count() + 1);
        let range = span_to_lsp_range(index.line_index(), doc.span);
        let opener_line = snapshot
            .get(..doc.span.start)
            .expect("the span start is in bounds")
            .matches('\n')
            .count();
        let expected_start_line = u32::try_from(opener_line).expect("line count fits in u32");
        prop_assert_eq!(range.start.line, expected_start_line);
        let end_line = snapshot
            .get(..doc.span.end)
            .expect("the span end is in bounds")
            .matches('\n')
            .count();
        let expected_end_line = u32::try_from(end_line).expect("line count fits in u32");
        prop_assert_eq!(range.end.line, expected_end_line);
        prop_assert_eq!(
            range.start.character,
            0u32,
            "the block starts at the start of the opener line, indentation included"
        );
        prop_assert!(block.starts_with("      "), "the block keeps its indentation");
        let last_line = block.rsplit('\n').next().unwrap_or("");
        let expected_end_character = u32::try_from(last_line.len()).expect("line fits in u32");
        prop_assert_eq!(range.end.character, expected_end_character);
    }
}
