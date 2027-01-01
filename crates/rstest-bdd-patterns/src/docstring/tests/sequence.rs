//! Sequence-level search ranges derived from the parsed `gherkin` steps.
//!
//! These pin `step_search_in_sequence`, which resolves the following step by
//! index; the property and AST tests only exercise `step_searches` and the
//! single-step `step_search`.

use gherkin::{Feature, GherkinEnv};

use super::super::{step_search, step_search_in_sequence};

fn parse(source: &str) -> Feature {
    match Feature::parse(source, GherkinEnv::default()) {
        Ok(feature) => feature,
        Err(error) => panic!("the fixture must parse: {error}; {source:?}"),
    }
}

#[test]
fn each_sequence_index_gets_its_own_step_range() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given first\n",
        "    And second\n",
        "    And third\n",
    );
    let feature = parse(source);
    let Some(scenario) = feature.scenarios.first() else {
        panic!("the fixture has a scenario");
    };
    let steps = &scenario.steps;
    assert_eq!(steps.len(), 3, "the fixture has three steps");
    let mut previous_end = 0usize;
    for (index, step) in steps.iter().enumerate() {
        let Some(range) = step_search_in_sequence(source.len(), steps, index, scenario.span.end)
        else {
            panic!("index {index} must have a search range");
        };
        assert_eq!(
            range.start, step.span.end,
            "the search for step {index} starts after its directive"
        );
        assert!(
            range.start >= previous_end,
            "step {index} starts after the previous step's directive"
        );
        let next = steps.get(index + 1);
        let expected = step_search(source.len(), step, next, scenario.span.end);
        assert_eq!(
            range, expected,
            "the sequence range agrees with the single-step helper for step {index}"
        );
        previous_end = range.start;
    }
    let second = step_search_in_sequence(source.len(), steps, 1, scenario.span.end)
        .expect("the middle step has a range");
    let third_start = source.find("And third").expect("third directive");
    assert_eq!(
        second.end, third_start,
        "the middle step's range ends at the following step's directive"
    );
    let last = step_search_in_sequence(source.len(), steps, 2, scenario.span.end)
        .expect("the last step has a range");
    assert!(
        last.end <= source.len(),
        "the last step's range stays inside the source: {last:?}"
    );
}

#[test]
fn an_index_at_or_past_the_end_has_no_range() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given only\n",
        "      \"\"\"\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let feature = parse(source);
    let Some(scenario) = feature.scenarios.first() else {
        panic!("the fixture has a scenario");
    };
    let steps = &scenario.steps;
    assert_eq!(steps.len(), 1, "the fixture has one step");
    let Some(range) = step_search_in_sequence(source.len(), steps, 0, scenario.span.end) else {
        panic!("the only step must have a range");
    };
    let closer_end = source
        .find("      \"\"\"\n")
        .map(|start| start + "      \"\"\"\n".len())
        .expect("the closing fence line");
    assert!(
        range.end >= closer_end,
        "the only step's range reaches its closing fence: {range:?}"
    );
    assert_eq!(
        step_search_in_sequence(source.len(), steps, 1, scenario.span.end),
        None,
        "an index at the step count has no range"
    );
    assert_eq!(
        step_search_in_sequence(source.len(), steps, usize::MAX, scenario.span.end),
        None,
        "an index far past the step count has no range"
    );
}
