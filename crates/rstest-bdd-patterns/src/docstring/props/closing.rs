//! Closing-fence shapes agree with the pinned parser and the tests reject them.
//!
//! Each generated block's accepted closing shapes are parsed by the real
//! `gherkin` 0.16 parser, and the same source with non-comment text after the
//! first matching fence is rejected by both the parser and the locator.

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;

use super::{
    super::{DocStringScanError, locate},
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
