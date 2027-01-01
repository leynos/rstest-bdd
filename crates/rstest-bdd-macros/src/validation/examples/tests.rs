//! Tests for raw Examples width validation and delimiter counting.

use gherkin::{Feature, GherkinEnv};
use rstest::rstest;

use super::{
    RowLocation,
    raw::count_row_columns,
    validate_example_table_spans,
    validate_examples_in_feature_text,
    validate_row_width,
};

fn text_error(source: &str) -> String {
    match validate_examples_in_feature_text(source) {
        Ok(()) => panic!("expected validation to fail"),
        Err(tokens) => tokens.to_string(),
    }
}

fn span_error(source: &str) -> Result<String, String> {
    let feature = Feature::parse(source, GherkinEnv::default()).map_err(|error| {
        format!("fixture must parse so the span validator is exercised: {error}")
    })?;
    match validate_example_table_spans(source, &feature) {
        Ok(()) => Err("expected span validation to fail".to_owned()),
        Err(tokens) => Ok(tokens.to_string()),
    }
}

fn assert_contains(message: &str, expected_error: &str) {
    assert!(
        message.contains(expected_error),
        "expected `{expected_error}` in diagnostic, got: {message}",
    );
}

fn assert_span_error(source: &str, expected_error: &str) -> Result<(), String> {
    let message = span_error(source)?;
    assert_contains(&message, expected_error);
    Ok(())
}

#[rstest]
#[case("| a | b |", Some(2))]
#[case("| value |", Some(1))]
#[case("||", Some(1))]
#[case("| |", Some(1))]
#[case("", None)]
#[case("| a \\| b | c |", Some(2))]
#[case("| a \\\\| b |", Some(2))]
#[case("| a | # comment | with pipe", Some(1))]
#[case("| a | # comment", Some(1))]
fn counts_cells_with_gherkin_escape_rules(#[case] row: &str, #[case] expected: Option<usize>) {
    assert_eq!(
        count_row_columns(row),
        expected,
        "row `{row}` should count cells using unescaped delimiters only",
    );
}

#[rstest]
#[case::matching_columns(concat!(
    "Feature: f\n",
    "  Scenario Outline: s\n",
    "    Examples:\n",
    "      | a | b |\n",
    "      | 1 | 2 |\n",
    "      | 3 | 4 |\n",
))]
#[case::escaped_pipes(concat!(
    "Feature: f\n",
    "  Scenario Outline: s\n",
    "    Examples:\n",
    "      | value | other |\n",
    "      | a \\| b | c |\n",
    "      | \\\\ | d |\n",
))]
#[case::crlf_and_missing_final_newline(concat!(
    "Feature: f\r\n",
    "Scenario Outline: s\r\n",
    "Examples:\r\n",
    "| a | b |\r\n",
    "| 1 | 2 |",
))]
#[case::examples_like_docstring(concat!(
    "Feature: f\n",
    "  Scenario: s\n",
    "    Given a step\n",
    "      \"\"\"\n",
    "      Examples:\n",
    "      | a | b |\n",
    "      | 1 |\n",
    "      \"\"\"\n",
))]
#[case::examples_like_feature_description(concat!(
    "Feature: f\n",
    "  Examples:\n",
    "    | a | b |\n",
    "    | 1 |\n",
))]
#[case::tableless_block(concat!(
    "Feature: f\n",
    "  Scenario Outline: s\n",
    "    Given a step <a>\n",
    "    Examples:\n",
))]
fn accepts_sources_without_a_width_mismatch(#[case] source: &str) {
    assert!(
        validate_examples_in_feature_text(source).is_ok(),
        "source should validate without a width mismatch: {source:?}",
    );
}

#[rstest]
#[case::surplus_cell(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Examples:\n",
        "      | a | b |\n",
        "      | 1 | 2 |\n",
        "      | 3 | 4 | 5 |\n"
    ),
    "Malformed Examples table at line 4: row 3 has 3 columns, expected 2"
)]
#[case::short_cell(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Examples:\n",
        "      | a | b | c |\n",
        "      | 1 | 2 | 3 |\n",
        "      | 4 | 5 |\n"
    ),
    "Malformed Examples table at line 4: row 3 has 2 columns, expected 3"
)]
#[case::later_block(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <a>\n",
        "    Examples: first\n",
        "      | a | b |\n",
        "      | 1 | 2 |\n",
        "    Examples: second\n",
        "      | a | b |\n",
        "      | 1 | 2 |\n",
        "      | 3 | 4 | 5 |\n"
    ),
    "Malformed Examples table at line 8: row 3 has 3 columns, expected 2"
)]
#[case::blank_after_header(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Examples:\n",
        "      | a | b |\n",
        "\n",
        "      | 1 |\n"
    ),
    "Malformed Examples table at line 4: row 2 has 1 columns, expected 2"
)]
#[case::comment_after_header(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Examples:\n",
        "      | a | b |\n",
        "      # comment\n",
        "      | 1 |\n"
    ),
    "Malformed Examples table at line 4: row 2 has 1 columns, expected 2"
)]
#[case::blank_after_data_row(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Examples:\n",
        "      | a | b |\n",
        "      | 1 | 2 |\n",
        "\n",
        "      | 3 |\n"
    ),
    "Malformed Examples table at line 4: row 3 has 1 columns, expected 2"
)]
#[case::comment_after_data_row(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Examples:\n",
        "      | a | b |\n",
        "      | 1 | 2 |\n",
        "      # comment\n",
        "      | 3 |\n"
    ),
    "Malformed Examples table at line 4: row 3 has 1 columns, expected 2"
)]
fn reports_raw_table_width_mismatch(#[case] source: &str, #[case] expected_error: &str) {
    let message = text_error(source);
    assert_contains(&message, expected_error);
}

#[test]
fn span_validation_catches_a_row_the_parser_truncated() -> Result<(), String> {
    let source = concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <a>\n",
        "    Examples:\n",
        "      | a | b |\n",
        "      | 1 | 2 | 3 |\n",
    );
    let feature = Feature::parse(source, GherkinEnv::default())
        .expect("gherkin truncates the overlong row and accepts the feature");
    let table = feature
        .scenarios
        .first()
        .and_then(|scenario| scenario.examples.first())
        .and_then(|examples| examples.table.as_ref())
        .expect("the fixture should expose the parsed Examples table");
    let parsed_width = table.row_width();
    assert_eq!(
        parsed_width, 2,
        "the parser should have truncated the row before validation sees it",
    );
    assert_span_error(
        source,
        "Malformed Examples table at line 5: row 2 has 3 columns, expected 2",
    )
}

#[test]
fn span_validation_catches_a_truncated_final_row_without_a_final_newline() -> Result<(), String> {
    let source = concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <a>\n",
        "    Examples:\n",
        "      | a |\n",
        "      | apple | orange |",
    );
    let feature = Feature::parse(source, GherkinEnv::default())
        .expect("gherkin truncates the overlong final row and accepts the feature");
    let table = feature
        .scenarios
        .first()
        .and_then(|scenario| scenario.examples.first())
        .and_then(|examples| examples.table.as_ref())
        .expect("the fixture should expose the parsed Examples table");
    assert_eq!(
        table.row_width(),
        1,
        "the parser should have truncated the final row before validation sees it",
    );
    assert_span_error(
        source,
        "Malformed Examples table at line 5: row 2 has 2 columns, expected 1",
    )
}

#[test]
fn span_validation_handles_later_blocks_and_rules() -> Result<(), String> {
    let source = concat!(
        "Feature: f\n",
        "  Rule: r\n",
        "    Scenario Outline: s\n",
        "      Given a step <a>\n",
        "      Examples: first\n",
        "        | a |\n",
        "        | 1 |\n",
        "      Examples: second\n",
        "        | a | b |\n",
        "        | 2 | 3 |\n",
        "        | 4 | 5 | 6 |\n",
    );
    assert_span_error(
        source,
        "Malformed Examples table at line 9: row 3 has 3 columns, expected 2",
    )
}

#[test]
fn span_validation_accepts_escaped_pipes_and_no_final_newline() {
    let source = concat!(
        "Feature: f\r\n",
        "  Scenario Outline: s\r\n",
        "    Given a step <a>\r\n",
        "    Examples:\r\n",
        "      | a | b |\r\n",
        "      | x \\| y | z |",
    );
    let feature =
        Feature::parse(source, GherkinEnv::default()).expect("escaped-pipe fixture should parse");

    assert!(
        validate_example_table_spans(source, &feature).is_ok(),
        "escaped pipes and missing final newlines should validate on parsed spans",
    );
}

#[test]
fn parsed_row_width_error_names_block_and_local_row() {
    let row = vec!["1".to_owned(), "2".to_owned()];
    let Err(tokens) = validate_row_width(&row, 1, RowLocation::new(2, 0, 7)) else {
        panic!("expected a width mismatch");
    };
    let message = tokens.to_string();
    assert_contains(
        &message,
        "Examples block 1 (line 7): row 2 has 2 columns, expected 1",
    );
}
