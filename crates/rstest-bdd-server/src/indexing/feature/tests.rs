//! Tests for feature file indexing.

use gherkin::StepType;
use tempfile::TempDir;

use super::*;

fn index_feature(path: &std::path::Path, source: &str) -> FeatureFileIndex {
    match index_feature_source(path.to_path_buf(), source) {
        Ok(index) => index,
        Err(error) => panic!("index feature source: {error}"),
    }
}

#[test]
fn indexes_steps_tables_docstrings_and_example_columns() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("demo.feature");

    let feature = concat!(
        "Feature: demo\n",
        "  Scenario Outline: outline\n",
        "    Given a message\n",
        "      \"\"\"\n",
        "      hello\n",
        "      \"\"\"\n",
        "    When numbers\n",
        "      | a | b |\n",
        "      | 1 | 2 |\n",
        "    Then result is <Result>\n",
        "    Examples:\n",
        "      | Result | Extra |\n",
        "      | ok     | x     |\n",
    );

    let index = index_feature(&path, feature);
    assert_eq!(index.steps.len(), 3);
    assert_eq!(index.example_columns.len(), 2);
    let first_column = index
        .example_columns
        .first()
        .expect("expected example columns");
    assert_eq!(first_column.name, "Result");
    let second_column = index
        .example_columns
        .get(1)
        .expect("expected second example column");
    assert_eq!(second_column.name, "Extra");

    let given = index.steps.first().expect("expected indexed steps");
    assert_eq!(given.keyword.trim(), "Given");
    assert!(given.docstring.is_some());
    let doc = given.docstring.as_ref().expect("doc string present");
    assert!(doc.span.start < doc.span.end);

    let when = index.steps.get(1).expect("expected second step");
    assert_eq!(when.keyword.trim(), "When");
    assert!(when.table.is_some());
    let table = when.table.as_ref().expect("table present");
    let first_row = table.rows.first().expect("table should have rows");
    assert_eq!(first_row, &vec!["a".to_owned(), "b".to_owned()]);
    assert!(table.span.start < table.span.end);

    // Verify scenario outline indexing
    assert_eq!(index.scenario_outlines.len(), 1);
    let outline = index
        .scenario_outlines
        .first()
        .expect("expected scenario outline");
    assert_eq!(outline.name, "outline");
    assert_eq!(outline.step_indices, vec![0, 1, 2]);
    assert_eq!(outline.examples.len(), 1);

    let examples_table = outline.examples.first().expect("expected examples table");
    assert_eq!(examples_table.columns.len(), 2);
    let first_col = examples_table.columns.first().expect("first column");
    let second_col = examples_table.columns.get(1).expect("second column");
    assert_eq!(first_col.name, "Result");
    assert_eq!(second_col.name, "Extra");
}

#[test]
fn indexes_multiple_examples_tables() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("multi.feature");

    let feature = concat!(
        "Feature: multi\n",
        "  Scenario Outline: outline\n",
        "    Given I have <count> items\n",
        "    Examples: first\n",
        "      | count |\n",
        "      | 1     |\n",
        "    Examples: second\n",
        "      | count | extra |\n",
        "      | 2     | x     |\n",
    );

    let index = index_feature(&path, feature);
    assert_eq!(index.scenario_outlines.len(), 1);

    let outline = index
        .scenario_outlines
        .first()
        .expect("expected scenario outline");
    assert_eq!(outline.examples.len(), 2);

    let first_table = outline.examples.first().expect("first table");
    assert_eq!(first_table.columns.len(), 1);
    let first_col = first_table.columns.first().expect("first column");
    assert_eq!(first_col.name, "count");

    let second_table = outline.examples.get(1).expect("second table");
    assert_eq!(second_table.columns.len(), 2);
    let col0 = second_table.columns.first().expect("first col");
    let col1 = second_table.columns.get(1).expect("second col");
    assert_eq!(col0.name, "count");
    assert_eq!(col1.name, "extra");
}

#[test]
fn regular_scenario_not_indexed_as_outline() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("regular.feature");

    let feature = concat!(
        "Feature: regular\n",
        "  Scenario: not an outline\n",
        "    Given a step\n",
    );

    let index = index_feature(&path, feature);
    assert_eq!(index.steps.len(), 1);
    assert!(
        index.scenario_outlines.is_empty(),
        "regular scenarios should not be indexed as outlines"
    );
}

/// Slice the indexed normalized source at a span for span assertions.
fn source_at(index: &FeatureFileIndex, span: gherkin::Span) -> &str {
    let Some(text) = index.source.get(span.start..span.end) else {
        panic!(
            "span {:?} is outside the indexed source (length {})",
            span,
            index.source.len(),
        );
    };
    text
}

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
        source_at(&index, outline.span).contains("Scenario Outline: rule outline"),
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
        source_at(&index, column.span),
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
        source_at(&index, example_column.span),
        "value",
        "Examples table span must cover its own header cell",
    );
}

#[test]
fn indexes_rule_only_outline_once() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("rule_only.feature");
    let feature = concat!(
        "Feature: rule only\n",
        "  Rule: only rule\n",
        "    Scenario Outline: only outline\n",
        "      Given a value <value>\n",
        "      Examples:\n",
        "        | value |\n",
        "        | one   |\n",
    );

    let index = index_feature(&path, feature);
    assert_eq!(
        index.steps.len(),
        1,
        "a rule-only feature must index its scenario steps exactly once",
    );
    assert_eq!(
        index.scenario_outlines.len(),
        1,
        "a rule-only feature must index its outline exactly once",
    );
    let outline = index
        .scenario_outlines
        .first()
        .expect("rule-only outline should be indexed");
    assert!(
        source_at(&index, outline.span).contains("Scenario Outline: only outline"),
        "the rule-only outline span must start at its own declaration",
    );
    assert_eq!(
        index.example_columns.len(),
        1,
        "a rule-only feature must index its Examples column exactly once",
    );
}

#[test]
fn wildcard_step_continues_previous_primary_keyword() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("star.feature");
    let feature = concat!(
        "Feature: star\n",
        "  Scenario: bullet after then\n",
        "    Given a ledger\n",
        "    When a payment\n",
        "    Then a fee\n",
        "    * the ledger balances\n",
        "    And a final check\n",
    );

    let index = index_feature(&path, feature);
    let step_types: Vec<StepType> = index.steps.iter().map(|step| step.step_type).collect();
    assert_eq!(
        step_types,
        vec![
            StepType::Given,
            StepType::When,
            StepType::Then,
            StepType::Then,
            StepType::Then,
        ],
        "a `*` step and a following conjunction must continue the previous primary keyword",
    );
    let wildcard = index
        .steps
        .iter()
        .find(|step| step.text == "the ledger balances")
        .expect("wildcard step should be indexed");
    assert_eq!(
        wildcard.keyword.trim(),
        "*",
        "the raw keyword stays visible for diagnostics",
    );
}

#[test]
fn wildcard_after_background_continues_the_background_keyword() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("star_background.feature");
    let feature = concat!(
        "Feature: star background\n",
        "  Background:\n",
        "    Then a shared precondition\n",
        "  Scenario: reported\n",
        "    * the outcome\n",
    );

    let index = index_feature(&path, feature);
    let wildcard = index.steps.last().expect("scenario step should be indexed");
    assert_eq!(
        wildcard.step_type,
        StepType::Then,
        "a leading `*` must continue the background's last primary keyword",
    );
}

#[test]
fn leading_wildcard_without_context_defaults_to_given() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("star_leading.feature");
    let feature = concat!(
        "Feature: star leading\n",
        "  Scenario: bullet first\n",
        "    * a precondition\n",
    );

    let index = index_feature(&path, feature);
    let wildcard = index
        .steps
        .first()
        .expect("wildcard step should be indexed");
    assert_eq!(
        wildcard.step_type,
        StepType::Given,
        "a `*` before any primary keyword must default to Given",
    );
}

#[test]
fn docstring_span_includes_backtick_delimiters() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("ticks.feature");
    let feature = concat!(
        "Feature: demo\n",
        "  Scenario: s\n",
        "    Given a message\n",
        "      ```\n",
        "      hello\n",
        "      ```\n",
    );
    let index = index_feature(&path, feature);

    assert!(index.source.ends_with('\n'));
    let step = index.steps.first().expect("expected indexed step");
    let doc = step.docstring.as_ref().expect("doc string present");
    let doc_text = feature
        .get(doc.span.start..doc.span.end)
        .expect("doc span should be valid for source");
    assert!(doc_text.contains("```"));
}
