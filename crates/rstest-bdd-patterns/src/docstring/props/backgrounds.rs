//! Background and Rule document shapes: annotated and bare agreement.
//!
//! Feature backgrounds, feature scenarios, Rule backgrounds and Rule
//! scenarios are each exercised through the shared locator and the real
//! parser; the generated annotation is recognized and removed, and the
//! rewritten document parses to the same DocString as its bare twin.

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;

use super::{
    super::{locate, step_searches},
    body_line,
    fence,
};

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
