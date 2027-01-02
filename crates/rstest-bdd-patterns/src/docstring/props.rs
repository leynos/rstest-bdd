//! Property tests for the bounded DocString source utility.
//!
//! The generators cover both fence families, opaque annotations (arbitrary
//! non-blank trimmed text), blank and comment prefixes, CRLF and LF line
//! endings, non-ASCII text before and inside the block, and adjacent steps.
//! The expectations are computed from the generated parts, so a wrong
//! delimiter or range decision fails directly.

use std::ops::Range;

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;

use super::{DocStringScanError, Fence, locate, splice_removals, step_search, step_searches};

/// The fence family and its delimiter text.
pub(super) fn fence() -> impl Strategy<Value = (&'static str, Fence)> {
    prop::sample::select(vec![("\"\"\"", Fence::Quotes), ("```", Fence::Backticks)])
}

/// One optional opaque annotation suffix, including its padding rule.
///
/// The generated text avoids the two fence characters so the opener line can
/// never carry an accidental closing run; otherwise it is arbitrary, showing
/// that the locator accepts any non-blank trimmed suffix verbatim.
fn annotation() -> impl Strategy<Value = String> {
    prop::option::of((
        "[A-Za-z0-9 /.;,_+:=(){}\\[\\]é😀-]{1,16}",
        prop::sample::select(vec!["", " ", "  ", "\t"]),
        prop::sample::select(vec!["", " ", "  ", "\t"]),
    ))
    .prop_map(|choice| {
        let Some((body, before, after)) = choice else {
            return String::new();
        };
        let trimmed = body.trim();
        if trimmed.is_empty() {
            String::new()
        } else {
            format!("{before}{trimmed}{after}")
        }
    })
}

/// A line ending in the fixture.
fn line_ending() -> impl Strategy<Value = &'static str> { prop::sample::select(vec!["\n", "\r\n"]) }

/// A prefix line that may precede an opener: blank or comment.
fn prefix() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        String::new(),
        "      # note".to_owned(),
        "      ".to_owned(),
        "  # another".to_owned(),
    ])
}

/// A body fragment with no delimiter, comment, line break or leading space.
///
/// Astral characters are included so UTF-8 and UTF-16 offsets differ inside
/// a block whose ranges must still be byte offsets into the original source.
pub(super) fn body_line() -> impl Strategy<Value = String> {
    (
        prop::sample::select(vec!["", "😀", "🚀é", "𐐷x"]),
        "[A-Za-z0-9éüß漢字_.,:-]{0,16}",
    )
        .prop_map(|(astral, text)| format!("{astral}{text}"))
}

/// How the closing fence is laid out in a generated block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CloseShape {
    /// A line holding only the indented fence.
    OwnLine,
    /// The fence directly after the body text on its line.
    AfterBody,
    /// A line holding the fence followed by spaces and a `#` comment.
    Comment,
    /// A line holding the fence followed by trailing spaces.
    Spaces,
}

/// The closing layout of a generated block.
fn close_shape() -> impl Strategy<Value = CloseShape> {
    prop::sample::select(vec![
        CloseShape::OwnLine,
        CloseShape::AfterBody,
        CloseShape::Comment,
        CloseShape::Spaces,
    ])
}

/// The generated parts of one valid DocString block.
#[derive(Clone, Debug)]
pub(super) struct Block {
    pub(super) fence: &'static str,
    pub(super) family: Fence,
    pub(super) annotation: String,
    pub(super) ending: &'static str,
    pub(super) prefix: String,
    pub(super) body: String,
    pub(super) close: CloseShape,
}

/// A strategy producing one valid block.
pub(super) fn block() -> impl Strategy<Value = Block> {
    (
        fence(),
        annotation(),
        line_ending(),
        prefix(),
        body_line(),
        close_shape(),
    )
        .prop_map(
            |((fence, family), annotation, ending, prefix, body, close)| Block {
                fence,
                family,
                annotation,
                ending,
                prefix,
                body,
                close,
            },
        )
}

mod backgrounds;
mod builder;
mod closing;

use builder::build;

/// The search range for the fixture's single step, derived from the AST.
fn step_range(source: &str) -> Range<usize> {
    let feature = Feature::parse(source, GherkinEnv::default()).expect("the fixture parses");
    let scenario = feature.scenarios.first().expect("the scenario is present");
    let step = scenario.steps.first().expect("the step is present");
    step_search(source.len(), step, None, scenario.span.end)
}

/// The DocString text the pinned parser attaches to the fixture's step.
fn parsed_docstring(source: &str) -> Option<String> {
    let feature = Feature::parse(source, GherkinEnv::default()).ok()?;
    let scenario = feature.scenarios.first()?;
    let step = scenario.steps.first()?;
    step.docstring.clone()
}

/// Independent test oracle for `textwrap` 0.16's `dedent`.
///
/// This mirrors the pinned dependency's algorithm so the property can assert
/// that the locator's `content` slice is exactly the text the parser dedents,
/// without calling the dependency from the test.
fn reference_dedent(text: &str) -> String {
    let prefix = common_prefix(text);
    let mut result = String::new();
    for line in text.lines() {
        if is_dedented_line(line, prefix)
            && let Some(tail) = line.get(prefix.len()..)
        {
            result.push_str(tail);
        }
        result.push('\n');
    }
    finish_dedent(result, text)
}

/// The common leading whitespace prefix of the text's non-blank lines.
fn common_prefix(text: &str) -> &str {
    let mut lines = text.lines();
    let Some(first) = lines.find(|line| line.chars().any(|ch| !ch.is_whitespace())) else {
        return "";
    };
    let mut prefix = first
        .char_indices()
        .find(|(_, ch)| !ch.is_whitespace())
        .map_or(first, |(idx, _)| first.get(..idx).unwrap_or(""));
    for line in lines {
        prefix = shorter_prefix(prefix, line);
    }
    prefix
}

/// Shorten `prefix` to the common prefix it shares with `line`.
fn shorter_prefix<'a>(prefix: &'a str, line: &str) -> &'a str {
    for ((idx, left), right) in line.char_indices().zip(prefix.chars()) {
        if left != right {
            return prefix.get(..idx).unwrap_or(prefix);
        }
    }
    prefix
}

/// Whether `line` starts with `prefix` and carries non-whitespace text.
///
/// Whitespace-only lines are omitted by the oracle, matching `textwrap`.
fn is_dedented_line(line: &str, prefix: &str) -> bool {
    line.starts_with(prefix) && line.chars().any(|ch| !ch.is_whitespace())
}

/// Drop the final added newline when the input did not end with one.
fn finish_dedent(mut result: String, text: &str) -> String {
    if result.ends_with('\n') && !text.ends_with('\n') {
        result.pop();
    }
    result
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// The scanner stays inside the supplied step-bounded range and reports
    /// every range consistently against the original snapshot.
    #[test]
    fn locate_reports_consistent_ranges(block in block()) {
        let fixture = build(&block);
        let search = step_range(&fixture.source);
        let location = locate(&fixture.source, search.clone())
            .expect("the scan succeeds")
            .expect("a block is present");
        prop_assert_eq!(location.fence, fixture.family);
        prop_assert_eq!(location.opener.clone(), fixture.opener.clone());
        prop_assert_eq!(location.closer.clone(), fixture.closer.clone());
        prop_assert_eq!(location.annotation.clone(), fixture.annotation.clone());
        prop_assert_eq!(location.content.clone(), fixture.content.clone());
        prop_assert_eq!(location.block.clone(), fixture.block.clone());
        prop_assert!(location.opener.start >= search.start);
        prop_assert!(location.closer.end <= search.end);
        prop_assert_eq!(location.block.start, fixture.opener.start - location.indent.len());
        let content_text = fixture
            .source
            .get(location.content.clone())
            .expect("the content range is in bounds");
        let parsed = parsed_docstring(&fixture.source)
            .expect("the generated feature parses to a DocString");
        let expected_dedent = reference_dedent(content_text);
        prop_assert_eq!(
            parsed.as_str(),
            expected_dedent.as_str(),
            "the raw content slice dedents to the parser's DocString text"
        );
        let trimmed = block.annotation.trim();
        let expected_text = if trimmed.is_empty() { None } else { Some(trimmed) };
        prop_assert_eq!(location.annotation_text(&fixture.source), expected_text);
        let rewritten = location.rewrite(&fixture.source);
        if let Some(annotation) = &fixture.annotation {
            let rewritten = rewritten.expect("the annotation is removed");
            let mut expected = fixture.source.clone();
            expected.replace_range(annotation.clone(), "");
            prop_assert_eq!(rewritten, expected);
        } else {
            prop_assert!(rewritten.is_none());
        }
    }

    /// The same block with and without its annotation parses to the same
    /// DocString through the real Gherkin parser, and no byte outside the
    /// annotated opener suffix is changed by the rewrite.
    #[test]
    fn annotated_and_bare_blocks_parse_identically(block in block()) {
        let fixture = build(&block);
        let search = step_range(&fixture.source);
        let location = locate(&fixture.source, search)
            .expect("the scan succeeds")
            .expect("a block is present");
        let Some(annotation) = fixture.annotation.clone() else {
            prop_assert!(location.rewrite(&fixture.source).is_none());
            return Ok(());
        };
        let mut expected = fixture.source.clone();
        expected.replace_range(annotation.clone(), "");
        let rewritten = location.rewrite(&fixture.source);
        prop_assert_eq!(rewritten.as_deref(), Some(expected.as_str()));
        let suffix = fixture.suffix.clone();
        let prefix_before = fixture.source.get(..suffix.start);
        let prefix_after = expected.get(..suffix.start);
        prop_assert_eq!(prefix_before, prefix_after);
        let tail_offset = suffix.start + suffix.len() - annotation.len();
        let source_tail = fixture.source.get(suffix.end..);
        let expected_tail = expected.get(tail_offset..);
        prop_assert_eq!(expected_tail, source_tail);
        prop_assert!(suffix.start <= annotation.start && annotation.end <= suffix.end);
        prop_assert!(fixture.source.get(annotation.clone()).is_some());
        let bare = fixture.source.replacen(&fixture.marker, block.fence, 1);
        let bare_feature = Feature::parse(&bare, GherkinEnv::default())
            .expect("the bare feature parses");
        let bare_doc = bare_feature
            .scenarios
            .first()
            .and_then(|scenario| scenario.steps.first())
            .and_then(|step| step.docstring.clone());
        let rewritten_feature = Feature::parse(&expected, GherkinEnv::default())
            .expect("the rewritten feature parses");
        let rewritten_doc = rewritten_feature
            .scenarios
            .first()
            .and_then(|scenario| scenario.steps.first())
            .and_then(|step| step.docstring.clone());
        prop_assert_eq!(rewritten_doc, bare_doc.clone());
        prop_assert!(bare_doc.is_some(), "the bare form carries the block");
    }

    /// A range ending before the block's closing fence reports a missing
    /// closer instead of scanning past the step.
    #[test]
    fn truncated_range_reports_missing_closer(block in block()) {
        let fixture = build(&block);
        let search = step_range(&fixture.source);
        let truncated = locate(&fixture.source, search.start..fixture.closer.start)
            .expect_err("the closer is outside the range");
        let expected_fence = fixture.family;
        let is_missing = matches!(
            truncated,
            DocStringScanError::MissingClosingFence { fence, .. } if fence == expected_fence
        );
        prop_assert!(is_missing, "expected a missing closer, got {truncated:?}");
    }

    /// Splicing removes exactly the annotation bytes and nothing else.
    #[test]
    fn splice_preserves_every_other_byte(
        block in block(),
        drop_empty in any::<bool>(),
    ) {
        let fixture = build(&block);
        let Some(annotation) = fixture.annotation.clone() else {
            prop_assert!(splice_removals(&fixture.source, Vec::new()).is_none());
            return Ok(());
        };
        if drop_empty && annotation.is_empty() {
            prop_assert!(splice_removals(&fixture.source, Vec::new()).is_none());
            return Ok(());
        }
        let removals = vec![annotation.clone()];
        let spliced = splice_removals(&fixture.source, removals).expect("the splice succeeds");
        let mut expected = fixture.source.clone();
        expected.replace_range(annotation.clone(), "");
        prop_assert_eq!(spliced, expected);
        let whole = 0..fixture.source.len() + 1;
        let beyond = vec![whole];
        prop_assert!(splice_removals(&fixture.source, beyond).is_none());
    }

    /// Adjacent steps keep their blocks separate: the first step's block
    /// never reaches the second step's closing fence.
    #[test]
    fn adjacent_steps_are_bounded_independently(
        (fence_text, _) in fence(),
        body in body_line(),
    ) {
        let source = format!(
            "Feature: f\n  Scenario: s\n    Given first\n      {fence_text}\n      {body}\n      {fence_text}\n    And second\n      {fence_text}\n      tail\n      {fence_text}\n"
        );
        let feature = Feature::parse(&source, GherkinEnv::default()).expect("feature parses");
        let searches = step_searches(&feature, source.len());
        prop_assert_eq!(searches.len(), 2);
        let second_directive = source.find("And second").expect("second step");
        let first_search = searches
            .first()
            .map(|search| search.search.clone())
            .expect("first search");
        let second_search = searches
            .get(1)
            .map(|search| search.search.clone())
            .expect("second search");
        let first = locate(&source, first_search.clone())
            .expect("first scan")
            .expect("first block");
        let second = locate(&source, second_search.clone())
            .expect("second scan")
            .expect("second block");
        prop_assert!(first.block.end <= second_directive);
        prop_assert_eq!(second.block.start, second_directive + "And second\n".len());
        prop_assert!(first_search.end <= second_directive);
        prop_assert!(second_search.start <= second.block.start);
        if !body.is_empty() {
            prop_assert!(first.block.end < second.block.start);
        }
    }
}
