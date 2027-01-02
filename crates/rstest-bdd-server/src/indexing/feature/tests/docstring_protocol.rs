//! Property tests for DocString protocol ranges against the original source.
//!
//! The language server converts a located block's byte span to UTF-16 protocol
//! coordinates through the cached line index of the same snapshot. These tests
//! hold the block span and its protocol range to the source text the index was
//! built from, including non-ASCII and astral prefixes, CRLF line endings and
//! every parser-accepted closing-fence shape. The expected positions are
//! computed independently of the line index, directly from the source text.

use std::fmt::Write as _;

use proptest::prelude::*;

use crate::{handlers::util::span_to_lsp_range, indexing::index_feature_source, lsp::Position};

/// How the generated closing fence is laid out.
#[derive(Clone, Copy, Debug)]
enum CloseForm {
    /// On a line of its own.
    OwnLine,
    /// Directly after the body text.
    AfterBody,
    /// On its own line followed by a `#` comment.
    Comment,
}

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
    /// The closing-fence layout.
    close: CloseForm,
}

/// Compute the LSP `(line, character)` of a byte offset in `source` directly
/// from its characters, independently of the server's cached line index.
fn utf16_position(source: &str, offset: usize) -> (u32, u32) {
    let mut line = 0u32;
    let mut character = 0u32;
    for (index, ch) in source.char_indices() {
        if index >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            character = 0;
        } else {
            // A scalar value encodes as one UTF-16 unit, or two when it is
            // outside the BMP: `len_utf16` is always 1 or 2.
            character += if ch.len_utf16() == 1 { 1 } else { 2 };
        }
    }
    (line, character)
}

/// Build a one-step feature whose DocString follows the fixture's parts.
///
/// Returns the source and the byte range of the block: from the start of the
/// opening line's indentation through the end of the closing line's body,
/// excluding its line ending. The range is derived from the generated parts,
/// not from the indexed span, so the assertions cannot be satisfied by a span
/// that merely round-trips through the line index.
fn feature(parts: &Features) -> (String, std::ops::Range<usize>) {
    let Features {
        prefix,
        fence,
        token,
        body,
        ending,
        close,
    } = parts;
    let open_line = format!("      {fence}{}{ending}", token.as_deref().unwrap_or(""));
    let before =
        format!("Feature: demo{ending}  Scenario: s{ending}    Given {prefix}step{ending}");
    let block_start = before.len();
    let mut source = format!("{before}{open_line}");
    match close {
        CloseForm::AfterBody => {
            let _ = write!(source, "      {body}{fence}");
        }
        CloseForm::OwnLine | CloseForm::Comment => {
            let _ = write!(source, "      {body}{ending}      {fence}");
            if matches!(close, CloseForm::Comment) {
                source.push_str(" # end");
            }
        }
    }
    let block_end = source.len();
    source.push_str(ending);
    (source, block_start..block_end)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// The reported protocol range covers exactly the original snapshot's
    /// block bytes and never the closing line's newline.
    #[test]
    fn protocol_range_matches_the_original_snapshot(
        prefix in "[A-Za-z0-9éüß漢字😀🚀 ]{0,8}",
        fence in prop::sample::select(vec!["\"\"\"", "```"]),
        token in prop::option::of("[A-Za-z0-9][A-Za-z0-9.+_/-]{0,6}"),
        body in "[A-Za-z0-9éüß漢字😀🚀_.,:-]{0,10}",
        ending in prop::sample::select(vec!["\n", "\r\n"]),
        close in prop::sample::select(vec![
            CloseForm::OwnLine,
            CloseForm::AfterBody,
            CloseForm::Comment,
        ]),
    ) {
        let parts = Features {
            prefix,
            fence: fence.to_owned(),
            token,
            body,
            ending: ending.to_owned(),
            close,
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
            !block.ends_with('\n'),
            "the block excludes the closing line's newline: {block:?}"
        );
        let (start_line, start_character) = utf16_position(snapshot, expected_block.start);
        let (end_line, end_character) = utf16_position(snapshot, expected_block.end);
        let expected_range = crate::lsp::Range {
            start: Position::new(start_line, start_character),
            end: Position::new(end_line, end_character),
        };
        let range = span_to_lsp_range(index.line_index(), doc.span);
        prop_assert_eq!(
            range,
            expected_range,
            "the protocol range is the independent UTF-16 conversion of the block"
        );
        prop_assert_eq!(start_character, 0u32);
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
    }
}

/// A source without a trailing newline is normalized before indexing; the
/// snapshot the line index uses is the normalized text, and the block's
/// protocol range is computed from that same snapshot.
#[test]
fn protocol_range_tracks_the_normalized_snapshot() {
    let source = concat!(
        "Feature: demo\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      body😀\n",
        "      \"\"\"",
    );
    let index = index_feature_source("boundary.feature".into(), source)
        .expect("the source without a final newline indexes");
    let snapshot = index.source();
    assert_eq!(
        snapshot,
        format!("{source}\n"),
        "the snapshot is the normalized text the parser saw"
    );
    let step = index.steps.first().expect("the step is indexed");
    let doc = step.docstring.as_ref().expect("the DocString is indexed");
    let block_start = snapshot
        .find("      \"\"\"")
        .expect("the opener is in the snapshot");
    let block_end = block_start + "      \"\"\"\n      body😀\n      \"\"\"".len();
    assert_eq!(
        snapshot.get(doc.span.start..doc.span.end),
        snapshot.get(block_start..block_end),
        "the block span is anchored to the normalized snapshot"
    );
    let range = span_to_lsp_range(index.line_index(), doc.span);
    let (start_line, start_character) = utf16_position(snapshot, block_start);
    let (end_line, end_character) = utf16_position(snapshot, block_end);
    assert_eq!(
        range,
        crate::lsp::Range {
            start: Position::new(start_line, start_character),
            end: Position::new(end_line, end_character),
        },
        "the protocol range uses the normalized snapshot's UTF-16 positions"
    );
    let closer_width = u32::try_from("      \"\"\"".len()).expect("the closer width fits in u32");
    assert_eq!(
        (end_line, end_character),
        (5, closer_width),
        "the astral body character counts as one UTF-16 unit on the body line"
    );
}
