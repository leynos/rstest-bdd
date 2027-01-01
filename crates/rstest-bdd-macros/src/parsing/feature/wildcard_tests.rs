//! Tests for resolving `*` wildcard steps during feature ingestion.
//!
//! The `gherkin` parser types every `*` as `Given`; these tests pin the
//! sequential resolver that continues the preceding primary keyword and
//! defaults to `Given` before any primary keyword.

use gherkin::StepType;

use super::support::{FeatureBuilder, StepBuilder};

/// Extract the resolved keywords for one scenario.
fn extracted_keywords(feature: &gherkin::Feature, index: usize) -> Vec<crate::StepKeyword> {
    let data =
        match crate::parsing::feature::extract_scenario_steps_from_feature(feature, Some(index)) {
            Ok(data) => data,
            Err(error) => panic!("scenario extraction should succeed: {error}"),
        };
    data.steps.iter().map(|step| step.keyword).collect()
}

#[test]
fn wildcard_step_continues_previous_primary_keyword() {
    let feature = FeatureBuilder::new("example")
        .with_scenario(
            "bullets",
            vec![
                StepBuilder::new(StepType::Given, "given").build(),
                StepBuilder::new(StepType::When, "when").build(),
                StepBuilder::new(StepType::Then, "then").build(),
                StepBuilder::new(StepType::Given, "continued")
                    .with_keyword("*")
                    .build(),
            ],
        )
        .build();

    assert_eq!(
        extracted_keywords(&feature, 0),
        vec![
            crate::StepKeyword::Given,
            crate::StepKeyword::When,
            crate::StepKeyword::Then,
            crate::StepKeyword::Then,
        ],
        "a `*` step must continue the previous primary keyword",
    );
}

#[test]
fn leading_wildcard_stays_given() {
    let feature = FeatureBuilder::new("example")
        .with_scenario(
            "leading bullet",
            vec![
                StepBuilder::new(StepType::Given, "first")
                    .with_keyword("*")
                    .build(),
                StepBuilder::new(StepType::Then, "result").build(),
            ],
        )
        .build();

    assert_eq!(
        extracted_keywords(&feature, 0),
        vec![crate::StepKeyword::Given, crate::StepKeyword::Then],
        "a `*` before any primary keyword must stay Given",
    );
}

#[test]
fn wildcard_after_background_continues_the_background_keyword() {
    let feature = FeatureBuilder::new("example")
        .with_background(vec![
            StepBuilder::new(StepType::Then, "precondition").build(),
        ])
        .with_scenario(
            "reported",
            vec![
                StepBuilder::new(StepType::Given, "outcome")
                    .with_keyword("*")
                    .build(),
            ],
        )
        .build();

    assert_eq!(
        extracted_keywords(&feature, 0),
        vec![crate::StepKeyword::Then, crate::StepKeyword::Then],
        "a leading `*` must continue the background's last primary keyword",
    );
}
