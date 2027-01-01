//! Tests for feature file indexing.

use gherkin::{Span, StepType};
use rstest::rstest;
use tempfile::TempDir;

use super::*;

mod docstring_protocol;

mod docstring_spans;
mod docstring_tests;
mod rule_indexing;
mod table_rows;

fn index_feature(path: &std::path::Path, source: &str) -> FeatureFileIndex {
    match index_feature_source(path.to_path_buf(), source) {
        Ok(index) => index,
        Err(error) => panic!("index feature source: {error}"),
    }
}

#[rstest]
fn source_length_guard_rejects_oversized_text() {
    let max = crate::util::MAX_LINE_INDEX_SOURCE_LEN;
    assert!(
        check_source_len(0, max).is_ok(),
        "an empty source should be indexable"
    );
    assert!(
        check_source_len(max - 1, max).is_ok(),
        "the largest supported source should be indexable"
    );
    let error = check_source_len(max, max);
    assert!(
        matches!(error, Err(FeatureIndexError::SourceTooLarge { .. })),
        "an oversized source should return SourceTooLarge, got {error:?}"
    );
}

#[rstest]
#[case("Feature: demo\n", 14)]
#[case("Feature: demo", 14)]
#[case("", 1)]
fn normalized_source_len_counts_the_appended_newline(
    #[case] source: &str,
    #[case] expected: usize,
) {
    assert_eq!(
        normalized_source_len(source),
        expected,
        "normalized length mismatch for {source:?}"
    );
}

#[rstest]
fn oversized_source_is_rejected_before_parsing() {
    let source = "this is not valid gherkin";
    let path = camino::Utf8PathBuf::from("oversized.feature");
    let error = index_feature_text_with_limit(
        path.into_std_path_buf(),
        FeatureSource::new(source),
        source.len(),
    );
    assert!(
        matches!(error, Err(FeatureIndexError::SourceTooLarge { .. })),
        "the size guard must reject before parsing, got {error:?}"
    );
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
    let Some(text) = index.source().get(span.start..span.end) else {
        panic!(
            "span {:?} is outside the indexed source (length {})",
            span,
            index.source().len(),
        );
    };
    text
}

/// Locate source spans for row texts in the order they appear.
fn expected_row_spans(source: &str, rows: &[&str]) -> Vec<Span> {
    let mut cursor = 0usize;
    rows.iter()
        .map(|row| {
            let Some(remaining) = source.get(cursor..) else {
                panic!("cursor {cursor} must split the source");
            };
            let Some(offset) = remaining.find(row) else {
                panic!("row {row:?} not found after byte {cursor}");
            };
            let start = cursor.saturating_add(offset);
            let end = start.saturating_add(row.len());
            cursor = end;
            Span { start, end }
        })
        .collect()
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

    assert!(
        index.source().ends_with('\n'),
        "the indexed source must end with a newline"
    );
    let step = index.steps.first().expect("expected indexed step");
    let doc = step.docstring.as_ref().expect("doc string present");
    let doc_text = feature
        .get(doc.span.start..doc.span.end)
        .expect("doc span should be valid for source");
    assert!(doc_text.contains("```"));
}
