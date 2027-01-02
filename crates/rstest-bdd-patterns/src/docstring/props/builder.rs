//! Fixture builder and expected byte ranges for generated DocString blocks.
//!
//! Every range is computed from the layout as the source is written, so the
//! property assertions never derive an expectation from the locator's own
//! output.

use std::ops::Range;

use super::{super::Fence, Block, CloseShape};

/// One generated block with the exact ranges its source must report.
pub(super) struct Fixture {
    pub(super) source: String,
    pub(super) marker: String,
    pub(super) family: Fence,
    pub(super) opener: Range<usize>,
    pub(super) closer: Range<usize>,
    pub(super) content: Range<usize>,
    pub(super) block: Range<usize>,
    pub(super) suffix: Range<usize>,
    pub(super) annotation: Option<Range<usize>>,
}

pub(super) fn build(block: &Block) -> Fixture {
    let indent = "      ";
    let mut source = format!(
        "Feature: f{0}  Scenario: s{0}    Given a step{0}",
        block.ending
    );
    if !block.prefix.is_empty() {
        source.push_str(&block.prefix);
        source.push_str(block.ending);
    }
    let opener_line_start = source.len();
    let opener_start = opener_line_start + indent.len();
    source.push_str(indent);
    source.push_str(block.fence);
    let opener_end = source.len();
    let suffix_start = opener_end;
    source.push_str(&block.annotation);
    let suffix = block.annotation.clone();
    source.push_str(block.ending);
    if block.close == CloseShape::AfterBody {
        source.push_str(indent);
        source.push_str(&block.body);
        let closer_start = source.len();
        source.push_str(block.fence);
        let closer_end = source.len();
        source.push_str(block.ending);
        return finish(FixtureParts {
            source,
            marker: format!("{}{}", block.fence, suffix),
            family: block.family,
            opener: opener_start..opener_end,
            closer: closer_start..closer_end,
            content: opener_end..closer_start,
            block: opener_line_start..closer_end,
            suffix: suffix_start..suffix_start + suffix.len(),
            annotation: annotation_range(&suffix, suffix_start),
        });
    }
    source.push_str(indent);
    source.push_str(&block.body);
    source.push_str(block.ending);
    source.push_str(indent);
    let closer_start = source.len();
    source.push_str(block.fence);
    let closer_end = source.len();
    if block.close == CloseShape::Comment {
        source.push_str(" # note");
    } else if block.close == CloseShape::Spaces {
        source.push_str("   ");
    }
    let line_body_end = source.len();
    source.push_str(block.ending);
    finish(FixtureParts {
        source,
        marker: format!("{}{}", block.fence, suffix),
        family: block.family,
        opener: opener_start..opener_end,
        closer: closer_start..closer_end,
        content: opener_end..closer_start,
        block: opener_line_start..line_body_end,
        suffix: suffix_start..suffix_start + suffix.len(),
        annotation: annotation_range(&suffix, suffix_start),
    })
}

/// The ranges assembled by [`build`] before packaging.
struct FixtureParts {
    source: String,
    marker: String,
    family: Fence,
    opener: Range<usize>,
    closer: Range<usize>,
    content: Range<usize>,
    block: Range<usize>,
    suffix: Range<usize>,
    annotation: Option<Range<usize>>,
}

/// Package the assembled ranges into a [`Fixture`].
fn finish(parts: FixtureParts) -> Fixture {
    Fixture {
        source: parts.source,
        marker: parts.marker,
        family: parts.family,
        opener: parts.opener,
        closer: parts.closer,
        content: parts.content,
        block: parts.block,
        suffix: parts.suffix,
        annotation: parts.annotation,
    }
}

/// The annotation range inside `suffix`, when its trimmed text is non-empty.
fn annotation_range(suffix: &str, suffix_start: usize) -> Option<Range<usize>> {
    let trimmed = suffix.trim();
    if trimmed.is_empty() {
        return None;
    }
    let offset = suffix
        .find(trimmed)
        .expect("the trimmed annotation is a substring of the suffix");
    Some(suffix_start + offset..suffix_start + offset + trimmed.len())
}
