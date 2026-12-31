//! Property tests for the bounded DocString source utility.
//!
//! The generators cover both fence families, legacy annotations, blank and
//! comment prefixes, CRLF and LF line endings, non-ASCII text before and
//! inside the block, and adjacent steps. The expectations are computed from
//! the generated parts, so a wrong delimiter or range decision fails directly.

use std::ops::Range;

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;

use super::{DocStringScanError, Fence, locate, splice_removals, step_search, step_searches};

/// The fence family and its delimiter text.
fn fence() -> impl Strategy<Value = (&'static str, Fence)> {
    prop::sample::select(vec![("\"\"\"", Fence::Quotes), ("```", Fence::Backticks)])
}

/// One optional legacy annotation suffix, including its padding rule.
fn annotation() -> impl Strategy<Value = String> {
    prop::option::of((
        "[A-Za-z0-9][A-Za-z0-9.+_/-]{0,8}",
        prop::option::of("[A-Za-z0-9=._-]{0,8}"),
        prop::sample::select(vec!["", " ", "  "]),
        prop::sample::select(vec!["", " ", "  "]),
    ))
    .prop_map(|choice| {
        let Some((token, parameters, before, after)) = choice else {
            return String::new();
        };
        parameters.map_or_else(
            || format!("{before}{token}{after}"),
            |params| format!("{before}{token}; {params}{after}"),
        )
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
fn body_line() -> impl Strategy<Value = String> { "[A-Za-z0-9éüß漢字_.,:-]{0,16}" }

/// The generated parts of one valid DocString block.
#[derive(Clone, Debug)]
struct Block {
    fence: &'static str,
    family: Fence,
    annotation: String,
    ending: &'static str,
    prefix: String,
    body: String,
}

/// A strategy producing one valid block.
fn block() -> impl Strategy<Value = Block> {
    (fence(), annotation(), line_ending(), prefix(), body_line()).prop_map(
        |((fence, family), annotation, ending, prefix, body)| Block {
            fence,
            family,
            annotation,
            ending,
            prefix,
            body,
        },
    )
}

/// One generated block with the exact ranges its source must report.
struct Fixture {
    source: String,
    marker: String,
    family: Fence,
    opener: Range<usize>,
    closer: Range<usize>,
    content: Range<usize>,
    suffix: Range<usize>,
    annotation: Option<Range<usize>>,
}

/// Build the fixture for a generated block, replacing the opener suffix with
/// `marker` so each range can be found by layout.
fn build(block: &Block) -> Fixture {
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
    let suffix_start = source.len();
    source.push_str(&block.annotation);
    let suffix = block.annotation.clone();
    source.push_str(block.ending);
    let body_start = source.len();
    source.push_str(indent);
    source.push_str(&block.body);
    source.push_str(block.ending);
    let closer_start = source.len() + indent.len();
    source.push_str(indent);
    source.push_str(block.fence);
    let closer_end = source.len();
    source.push_str(block.ending);
    let trimmed = suffix.trim();
    let annotation = if trimmed.is_empty() {
        None
    } else {
        let offset = suffix
            .find(trimmed)
            .expect("the trimmed annotation is a substring of the suffix");
        Some(suffix_start + offset..suffix_start + offset + trimmed.len())
    };
    Fixture {
        source,
        marker: format!("{}{}", block.fence, suffix),
        family: block.family,
        opener: opener_start..suffix_start,
        closer: closer_start..closer_end,
        content: body_start..closer_start - indent.len(),
        suffix: suffix_start..suffix_start + suffix.len(),
        annotation,
    }
}

/// The search range for the fixture's single step, derived from the AST.
fn step_range(source: &str) -> Range<usize> {
    let feature = Feature::parse(source, GherkinEnv::default()).expect("the fixture parses");
    let scenario = feature.scenarios.first().expect("the scenario is present");
    let step = scenario.steps.first().expect("the step is present");
    step_search(source.len(), step, None, scenario.span.end)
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
        prop_assert!(location.opener.start >= search.start);
        prop_assert!(location.closer.end <= search.end);
        prop_assert_eq!(location.block.start, fixture.opener.start - location.indent.len());
        prop_assert_eq!(location.block.end, fixture.closer.end);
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

/// Extract the DocString value of a named step, found by its text.
fn docstring_of(source: &str, step_text: &str) -> Option<String> {
    let feature = Feature::parse(source, GherkinEnv::default()).ok()?;
    let feature_steps = feature
        .background
        .iter()
        .flat_map(|background| background.steps.iter())
        .chain(
            feature
                .scenarios
                .iter()
                .flat_map(|scenario| scenario.steps.iter()),
        );
    let rule_steps = feature.rules.iter().flat_map(|rule| {
        rule.background
            .iter()
            .flat_map(|background| background.steps.iter())
            .chain(
                rule.scenarios
                    .iter()
                    .flat_map(|scenario| scenario.steps.iter()),
            )
    });
    feature_steps
        .chain(rule_steps)
        .find(|step| step.value == step_text)
        .and_then(|step| step.docstring.clone())
}

/// A bare Gherkin document shape: feature background, feature scenario,
/// rule background and rule scenario, each with one step.
fn document_shapes(fence_text: &str, annotation: &str, body: &str) -> Vec<String> {
    vec![
        format!(
            "Feature: f\n  Background:\n    Given prep step\n      {fence_text}{annotation}\n      {body}\n      {fence_text}\n  Scenario: s\n    When act\n"
        ),
        format!(
            "Feature: f\n  Scenario: s\n    Given act\n      {fence_text}{annotation}\n      {body}\n      {fence_text}\n"
        ),
        format!(
            "Feature: f\n  Rule: r\n    Background:\n      Given prep step\n        {fence_text}{annotation}\n        {body}\n        {fence_text}\n    Scenario: s\n      When act\n"
        ),
        format!(
            "Feature: f\n  Rule: r\n    Scenario: s\n      Given act\n        {fence_text}{annotation}\n        {body}\n        {fence_text}\n"
        ),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Feature and Rule backgrounds and scenarios all expose the same
    /// annotated/bare parse through the shared locator and the real parser.
    #[test]
    fn background_and_rule_documents_agree(
        (fence_text, family) in fence(),
        token in "[A-Za-z0-9][A-Za-z0-9.+_/-]{0,8}",
        body in body_line(),
    ) {
        for annotated in document_shapes(fence_text, &token, &body) {
            let feature = Feature::parse(&annotated, GherkinEnv::default())
                .expect("the generated feature parses");
            let searches = step_searches(&feature, annotated.len());
            prop_assert!(!searches.is_empty());
            let Some(search) = searches
                .iter()
                .find(|search| search.step.docstring.is_some())
            else {
                prop_assert!(false, "a generated step must carry a DocString");
                continue;
            };
            let location = locate(&annotated, search.search.clone())
                .expect("the scan succeeds")
                .expect("the block is present");
            prop_assert_eq!(location.fence, family);
            let Some(annotation) = location.annotation.clone() else {
                prop_assert!(false, "the generated annotation is recognized");
                continue;
            };
            prop_assert_eq!(
                annotated.get(annotation.clone()),
                Some(token.as_str())
            );
            prop_assert!(search.search.start <= location.opener.start);
            prop_assert!(location.block.end <= search.search.end);
            let rewritten = location.rewrite(&annotated).expect("annotation removed");
            let bare = annotated.replacen(
                &format!("{fence_text}{token}"),
                fence_text,
                1,
            );
            let bare_doc = docstring_of(&bare, "prep step")
                .or_else(|| docstring_of(&bare, "act"));
            let rewritten_doc = docstring_of(&rewritten, "prep step")
                .or_else(|| docstring_of(&rewritten, "act"));
            prop_assert!(bare_doc.is_some(), "the bare block parses");
            prop_assert_eq!(bare_doc, rewritten_doc);
        }
    }
}
