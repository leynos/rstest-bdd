//! Tests for authored step keywords and source lines.
//!
//! The failure-context block reports the keyword as written and the owning
//! container's line, so backgrounds and scenario steps must retain both values
//! through extraction.

use gherkin::{Feature, GherkinEnv};

use crate::parsing::feature::extract_scenario_steps_from_feature;

#[test]
fn captures_authored_keywords_and_lines_for_backgrounds_and_scenario_steps() {
    let source = concat!(
        "Feature: authored source\n",
        "  Background:\n",
        "    Given a background step\n",
        "\n",
        "  Rule: late\n",
        "    Background:\n",
        "      * a rule background step\n",
        "\n",
        "    Scenario: case\n",
        "      When an action\n",
        "      And a conjunction\n",
        "      Then a result\n",
    );
    let feature =
        Feature::parse(source, GherkinEnv::default()).expect("source fixture should parse");
    let data =
        extract_scenario_steps_from_feature(&feature, Some(0)).expect("rule case should extract");

    let sources: Vec<(&str, Option<u32>)> = data
        .steps
        .iter()
        .map(|step| (step.source.keyword.as_str(), step.source.line))
        .collect();
    assert_eq!(
        sources,
        vec![
            ("Given", Some(3)),
            ("*", Some(7)),
            ("When", Some(10)),
            ("And", Some(11)),
            ("Then", Some(12)),
        ],
        "each step must keep its authored keyword and its own source line",
    );
}
