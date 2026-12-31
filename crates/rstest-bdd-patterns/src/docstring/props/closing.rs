//! Closing-fence shapes agree with the pinned parser and the tests reject them.
//!
//! Each generated block's accepted closing shapes are parsed by the real
//! `gherkin` 0.16 parser, and the same source with non-comment text after the
//! first matching fence is rejected by both the parser and the locator.

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;

use super::{
    super::{DocStringScanError, locate, step_searches},
    body_line,
    fence,
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A first closing fence followed by non-comment text is rejected by both
    /// the pinned parser and the shared locator, for both fence families.
    #[test]
    fn invalid_closing_fence_agrees_with_the_parser(
        (fence_text, family) in fence(),
        token in "[A-Za-z0-9][A-Za-z0-9.+_/-]{0,6}",
        body in body_line(),
        trailing in prop::sample::select(vec!["x", " trailing", "\t text", " text#c"]),
    ) {
        let source = format!(
            "Feature: f\n  Scenario: s\n    Given a step\n      {fence_text}{token}\n      {body}{fence_text}{trailing}\n      {fence_text}\n"
        );
        let parsed = Feature::parse(&source, GherkinEnv::default());
        prop_assert!(
            parsed.is_err(),
            "the pinned parser rejects trailing text after the first closing fence: {source:?}"
        );
        let step_start = source
            .find("Given a step")
            .and_then(|offset| source.get(offset..)?.find('\n').map(|i| offset + i + 1))
            .expect("the step line ending");
        let body_line_start = source
            .get(step_start..)
            .and_then(|rest| rest.find('\n').map(|i| step_start + i + 1))
            .expect("the opener line ends");
        let first = body_line_start + "      ".len() + body.len();
        let located = locate(&source, step_start..source.len());
        prop_assert_eq!(
            located,
            Err(DocStringScanError::InvalidClosingFence {
                offset: first,
                fence: family,
            }),
            "the first fence candidate is reported invalid, never skipped"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A closing fence followed by a space and another step on the same line
    /// is accepted by the pinned parser; the AST search ends at that next
    /// step's keyword and the bounded locator still reports the full block.
    #[test]
    fn same_line_closer_before_a_next_step_agrees_with_the_parser(
        (fence_text, family) in fence(),
        token in "[A-Za-z0-9][A-Za-z0-9.+_/-]{0,6}",
        body in body_line().prop_map(|body| if body.is_empty() { "x".to_owned() } else { body }),
    ) {
        let source = format!(
            "Feature: f\n  Scenario: s\n    Given a step\n      {fence_text}{token}\n      {body}{fence_text} And another step\n"
        );
        let feature = Feature::parse(&source, GherkinEnv::default())
            .expect("the pinned parser accepts the same-line following step");
        let scenario = feature.scenarios.first().expect("the scenario is present");
        let first = scenario.steps.first().expect("the first step is present");
        let expected_doc = format!("{token}\n      {body}");
        prop_assert_eq!(first.docstring.clone(), Some(expected_doc.clone()));
        prop_assert_eq!(
            scenario.steps.get(1).map(|step| step.value.as_str()),
            Some("another step")
        );
        let searches = step_searches(&feature, source.len());
        let search = searches
            .first()
            .map(|entry| entry.search.clone())
            .expect("the first step has a search range");
        let next_start = source.find("And another step").expect("the next step text");
        prop_assert_eq!(search.end, next_start);
        let located = locate(&source, search)
            .expect("the bounded scan succeeds")
            .expect("the first step carries a DocString");
        prop_assert_eq!(located.fence, family);
        let content = source
            .get(located.content.clone())
            .expect("the content range is in bounds");
        prop_assert_eq!(content, expected_doc.as_str());
        let closer_at = source
            .find(&format!("{body}{fence_text} "))
            .expect("the closing line is present")
            + body.len();
        prop_assert_eq!(located.closer.clone(), closer_at..closer_at + fence_text.len());
        prop_assert_eq!(located.block.end, next_start);
        let annotation = located
            .annotation
            .as_ref()
            .and_then(|range| source.get(range.clone()));
        prop_assert_eq!(annotation, Some(token.as_str()));
    }
}
