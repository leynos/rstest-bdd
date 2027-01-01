//! Exactly-once indexing coverage for rule-owned scenarios.
//!
//! The mixed fixture keeps a feature-level scenario and outline alongside a
//! rule that declares its own background, scenario, and outline. Every case
//! and Examples row must be indexed exactly once, at its own source location,
//! and only the rule-owned outline may reference the rule background.

use super::*;
use crate::indexing::IndexedExamplesTable;

/// Feature text exercising direct and rule-owned cases with an outline each.
const MIXED_FEATURE: &str = concat!(
    "Feature: mixed rule\n",
    "  Background:\n",
    "    Given a feature setup\n",
    "  Scenario: feature case\n",
    "    When a feature action\n",
    "  Scenario Outline: feature outline\n",
    "    When a feature action with <value>\n",
    "    Examples:\n",
    "      | value |\n",
    "      | one   |\n",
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
    "        | one   |\n",
);

#[test]
fn indexes_rule_scenarios_and_outlines_exactly_once() {
    let index = mixed_index();
    assert_mixed_rule_steps(&index);
    let (feature_outline, rule_outline) = mixed_outlines(&index);
    assert_feature_outline(&index, feature_outline);
    assert_rule_outline(&index, rule_outline);
}

/// Index the shared mixed fixture.
fn mixed_index() -> FeatureFileIndex {
    let Ok(dir) = TempDir::new() else {
        panic!("the mixed fixture needs a temporary directory");
    };
    let path = dir.path().join("mixed_rule.feature");
    index_feature(&path, MIXED_FEATURE)
}

/// Assert the mixed feature's steps are indexed once in source order.
fn assert_mixed_rule_steps(index: &FeatureFileIndex) {
    let texts: Vec<&str> = index.steps.iter().map(|step| step.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "a feature setup",
            "a feature action",
            "a feature action with <value>",
            "a rule setup",
            "a rule outcome",
            "a rule outcome with <value>",
        ],
        "every step must be indexed exactly once, in source order",
    );
    let Some(feature_setup) = index.steps.first() else {
        panic!("the feature background step must be indexed");
    };
    assert_eq!(
        source_at(index, feature_setup.span),
        "Given a feature setup",
        "the feature background step span must cover its own source line",
    );
    let Some(rule_setup) = index.steps.get(3) else {
        panic!("the rule background step must be indexed");
    };
    assert_eq!(
        source_at(index, rule_setup.span),
        "Given a rule setup",
        "the rule background step span must cover its own source line",
    );
}

/// Select the feature-level and rule-owned outlines by name.
fn mixed_outlines(index: &FeatureFileIndex) -> (&IndexedScenarioOutline, &IndexedScenarioOutline) {
    assert_eq!(
        index.scenario_outlines.len(),
        2,
        "both the feature-level and rule-owned outlines must be indexed exactly once",
    );
    let feature_outline = outline_named(index, "feature outline");
    let rule_outline = outline_named(index, "rule outline");
    (feature_outline, rule_outline)
}

/// Find one indexed outline by its display name.
fn outline_named<'a>(index: &'a FeatureFileIndex, name: &str) -> &'a IndexedScenarioOutline {
    let Some(outline) = index
        .scenario_outlines
        .iter()
        .find(|outline| outline.name == name)
    else {
        panic!("{name} should be indexed");
    };
    outline
}

/// The feature-level outline references only the feature background.
fn assert_feature_outline(index: &FeatureFileIndex, outline: &IndexedScenarioOutline) {
    assert_eq!(
        outline.step_indices,
        vec![2],
        "the feature outline step indices must point at its own step",
    );
    assert_eq!(
        outline.background_step_indices,
        vec![0],
        "the direct outline must never pick up the rule background",
    );
    assert_eq!(
        source_at(index, outline.span).trim_end(),
        concat!(
            "Scenario Outline: feature outline\n",
            "    When a feature action with <value>\n",
            "    Examples:\n",
            "      | value |\n",
            "      | one   |",
        ),
        "the feature outline span must cover its own declaration and Examples",
    );

    let Some(examples) = outline.examples.first() else {
        panic!("the feature outline must index an Examples table");
    };
    assert_examples_header(index, examples, "value");
    let row_spans = examples.data_row_spans(index.source());
    assert_eq!(
        row_spans,
        expected_row_spans(index.source(), &["| one   |"]),
        "the direct outline's single Examples data row must have its own span",
    );
}

/// The rule-owned outline references both backgrounds and both data rows.
fn assert_rule_outline(index: &FeatureFileIndex, outline: &IndexedScenarioOutline) {
    assert_eq!(
        outline.step_indices,
        vec![5],
        "the rule outline step indices must point at its own step",
    );
    assert_eq!(
        outline.background_step_indices,
        vec![0, 3],
        "the rule outline must reference the feature and rule background steps",
    );
    assert_eq!(
        source_at(index, outline.span).trim_end(),
        concat!(
            "Scenario Outline: rule outline\n",
            "      Then a rule outcome with <value>\n",
            "      Examples:\n",
            "        | value |\n",
            "        | one   |\n",
            "        | one   |",
        ),
        "the rule outline span must cover its own declaration and Examples",
    );

    let Some(examples) = outline.examples.first() else {
        panic!("the rule outline must index an Examples table");
    };
    assert_examples_header(index, examples, "value");
    let row_spans = examples.data_row_spans(index.source());
    // The feature outline contributes the first identical row; the rule
    // outline's rows are the next two occurrences.
    let expected = expected_row_spans(index.source(), &["| one   |", "| one   |", "| one   |"])
        .into_iter()
        .skip(1)
        .collect::<Vec<_>>();
    assert_eq!(
        row_spans, expected,
        "identical values on different rows must keep distinct locations",
    );
    assert_ne!(
        row_spans.first(),
        row_spans.get(1),
        "identical row values must not collapse onto one span",
    );
}

/// Assert an Examples header column and its span.
fn assert_examples_header(index: &FeatureFileIndex, examples: &IndexedExamplesTable, name: &str) {
    let Some(column) = examples.columns.first() else {
        panic!("{name} Examples should have a header");
    };
    assert_eq!(
        column.name, name,
        "the indexed Examples header must name the placeholder column",
    );
    assert_eq!(
        source_at(index, column.span),
        name,
        "the header span must cover only the header cell",
    );
}

#[test]
fn indexes_a_rule_only_outline_exactly_once() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("rule_only.feature");
    let feature = concat!(
        "Feature: Rule only\n",
        "  Rule: late fees\n",
        "    Scenario Outline: rule outline\n",
        "      Then a rule outcome with <value>\n",
        "      Examples:\n",
        "        | value |\n",
        "        | one   |\n",
        "        | two   |\n",
    );
    let index = index_feature(&path, feature);

    let texts: Vec<&str> = index.steps.iter().map(|step| step.text.as_str()).collect();
    assert_eq!(
        texts,
        vec!["a rule outcome with <value>"],
        "a rule-only feature must index its own step exactly once",
    );
    assert_eq!(
        index.scenario_outlines.len(),
        1,
        "the rule-only outline must be indexed exactly once",
    );
    let outline = index
        .scenario_outlines
        .first()
        .expect("rule-only outline should be indexed");
    assert_eq!(
        outline.background_step_indices,
        Vec::<usize>::new(),
        "a rule-only outline without backgrounds must not invent one",
    );
    let Some(examples) = outline.examples.first() else {
        panic!("the rule outline must index an Examples table");
    };
    assert_eq!(
        examples.data_row_spans(index.source()),
        expected_row_spans(index.source(), &["| one   |", "| two   |"]),
        "every rule-only Examples data row must have its own exact span",
    );
}

/// Feature text whose Rule background, Rule scenario, and feature-level step
/// carry attributed `DocString`s that must not cross their container boundary.
const ATTRIBUTED_RULE_DOCSTRINGS: &str = concat!(
    "Feature: attributed docstrings\n",
    "  Scenario: feature case\n",
    "    Given a feature step\n",
    "      \"\"\"json\n",
    "      {\"scope\":\"feature\"}\n",
    "      \"\"\"\n",
    "  Rule: late fees\n",
    "    Background:\n",
    "      Given a rule setup\n",
    "        ```application/json; charset=utf-8\n",
    "        {\"scope\":\"rule-background\"}\n",
    "        ```\n",
    "    Scenario: rule case\n",
    "      When a rule action\n",
    "        \"\"\"text\n",
    "        rule-scenario-body\n",
    "        \"\"\"\n",
    "      Then a rule outcome without a docstring\n",
    "  Rule: early fees\n",
    "    Scenario: early case\n",
    "      Given an early step\n",
    "        \"\"\"other\n",
    "        early-body\n",
    "        \"\"\"\n",
);

#[test]
fn rule_owned_docstrings_stay_within_their_own_containers() {
    let Ok(dir) = TempDir::new() else {
        panic!("the attributed fixture needs a temporary directory");
    };
    let path = dir.path().join("attributed_rule.feature");
    let index = index_feature(&path, ATTRIBUTED_RULE_DOCSTRINGS);
    let source = index.source();
    let spans: Vec<(String, Option<Span>)> = index
        .steps
        .iter()
        .map(|step| {
            (
                step.text.clone(),
                step.docstring.as_ref().map(|doc| doc.span),
            )
        })
        .collect();
    let expected = [
        (
            "a feature step",
            Some(expected_docstring_span(
                source,
                "      \"\"\"json\n      {\"scope\":\"feature\"}\n      \"\"\"",
            )),
        ),
        (
            "a rule setup",
            Some(expected_docstring_span(
                source,
                "        ```application/json; charset=utf-8\n        {\"scope\":\"rule-background\"}\n        ```",
            )),
        ),
        (
            "a rule action",
            Some(expected_docstring_span(
                source,
                "        \"\"\"text\n        rule-scenario-body\n        \"\"\"",
            )),
        ),
        ("a rule outcome without a docstring", None),
        (
            "an early step",
            Some(expected_docstring_span(
                source,
                "        \"\"\"other\n        early-body\n        \"\"\"",
            )),
        ),
    ];
    assert_eq!(
        spans.len(),
        expected.len(),
        "every attributed step must be indexed exactly once: {spans:?}",
    );
    for ((text, actual), (expected_text, expected_span)) in spans.iter().zip(expected.iter()) {
        assert_eq!(text, expected_text, "steps must be indexed in source order");
        assert_eq!(
            actual, expected_span,
            "step `{text}` must report only its own DocString span",
        );
    }
}

/// Return the byte span of `block` within `source`.
fn expected_docstring_span(source: &str, block: &str) -> Span {
    let Some(start) = source.find(block) else {
        panic!("fixture source must contain the DocString block: {block:?}");
    };
    Span {
        start,
        end: start + block.len(),
    }
}
