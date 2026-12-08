//! Exactly-once indexing coverage for rule-owned scenarios.

use super::*;

#[test]
fn indexes_rule_scenarios_and_outlines_exactly_once() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("mixed_rule.feature");
    let feature = concat!(
        "Feature: mixed rule\n",
        "  Background:\n",
        "    Given a feature setup\n",
        "  Scenario: feature case\n",
        "    When a feature action\n",
        "  Rule: late fees\n",
        "    Background:\n",
        "      Given a rule setup\n",
        "    Scenario: rule case\n",
        "      Then a rule outcome\n",
        "    Scenario Outline: rule outline\n",
        "      Then a rule outcome with <value>\n",
        "      Examples:\n",
        "        | value |\n",
        "        | one   |\n",
    );

    let index = index_feature(&path, feature);
    assert_mixed_rule_steps(&index);
    let outline = assert_rule_outline(&index);
    assert_rule_outline_examples(&index, outline);
}

/// Assert the mixed feature's steps are indexed once in source order.
fn assert_mixed_rule_steps(index: &FeatureFileIndex) {
    let texts: Vec<&str> = index.steps.iter().map(|step| step.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "a feature setup",
            "a feature action",
            "a rule setup",
            "a rule outcome",
            "a rule outcome with <value>",
        ],
        "every rule step must be indexed exactly once, in source order",
    );
}

/// Assert the rule outline is indexed once at its own declaration.
fn assert_rule_outline(index: &FeatureFileIndex) -> &IndexedScenarioOutline {
    assert_eq!(
        index.scenario_outlines.len(),
        1,
        "only the rule's outline should be indexed as an outline",
    );
    let outline = index
        .scenario_outlines
        .first()
        .expect("rule outline should be indexed");
    assert_eq!(
        outline.name, "rule outline",
        "the indexed outline must be the rule-owned one",
    );
    assert!(
        source_at(index, outline.span).contains("Scenario Outline: rule outline"),
        "the outline span must start at its own declaration",
    );
    assert_eq!(
        outline.step_indices,
        vec![4],
        "outline step indices must point at the outline's own steps",
    );
    assert_eq!(
        outline.background_step_indices,
        vec![0, 2],
        "outline backgrounds must include feature and rule background steps",
    );
    outline
}

/// Assert the rule outline's Examples rows and columns are indexed once.
fn assert_rule_outline_examples(index: &FeatureFileIndex, outline: &IndexedScenarioOutline) {
    assert_eq!(
        index.example_columns.len(),
        1,
        "the rule outline's Examples column must be indexed exactly once",
    );
    let column = index
        .example_columns
        .first()
        .expect("rule outline example column should be indexed");
    assert_eq!(
        column.name, "value",
        "the indexed Examples column must be the rule outline's header",
    );
    assert_eq!(
        source_at(index, column.span),
        "value",
        "column span must cover the header cell in the rule outline",
    );

    let examples = outline
        .examples
        .first()
        .expect("rule outline Examples table should be indexed");
    let example_column = examples
        .columns
        .first()
        .expect("rule outline Examples header should be indexed");
    assert_eq!(
        example_column.name, "value",
        "the outline's Examples header must name the placeholder column",
    );
    assert_eq!(
        source_at(index, example_column.span),
        "value",
        "Examples table span must cover its own header cell",
    );
}
