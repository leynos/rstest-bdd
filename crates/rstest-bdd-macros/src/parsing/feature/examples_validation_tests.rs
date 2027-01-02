//! Integration tests for raw Examples width validation during feature loading.
//!
//! These exercise real `gherkin` parsing through `parse_and_load_feature`, so
//! they prove the validation runs before a feature is cached and in both
//! `compile-time-validation` feature configurations.

use std::io::Write;

use tempfile::NamedTempFile;

use super::{ScenarioData, parse_and_load_feature};

fn temp_feature(contents: &str) -> Result<NamedTempFile, String> {
    let mut file = NamedTempFile::new().map_err(|error| error.to_string())?;
    file.write_all(contents.as_bytes())
        .map_err(|error| error.to_string())?;
    Ok(file)
}

fn load_error(contents: &str) -> Result<String, String> {
    let file = temp_feature(contents)?;
    match parse_and_load_feature(file.path()) {
        Ok(_) => Err("expected feature loading to fail".to_owned()),
        Err(tokens) => Ok(tokens.to_string()),
    }
}

#[test]
fn rejects_a_truncated_final_row_without_a_final_newline() -> Result<(), String> {
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <a>\n",
        "    Examples:\n",
        "      | a |\n",
        "      | apple | orange |",
    ))?;
    assert!(
        message.contains("Malformed Examples table at line 5: row 2 has 2 columns, expected 1"),
        "raw span validation should catch the truncated final row: {message}",
    );
    Ok(())
}

#[test]
fn rejects_an_oversized_row_in_a_later_block() {
    let path = camino::Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rstest-bdd/tests/features/macros/outline_malformed_later_block.feature");
    let Err(tokens) = parse_and_load_feature(path.as_std_path()) else {
        panic!("the oversized later-block row should be rejected");
    };
    let message = tokens.to_string();
    assert!(
        message.contains("Malformed Examples table at line 9: row 3 has 3 columns, expected 2"),
        "raw span validation should report the later block's table line and local row: {message}",
    );
}

#[test]
fn reports_a_short_row_in_a_later_block_over_the_parse_error() -> Result<(), String> {
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <x>\n",
        "    Examples: first\n",
        "      | x |\n",
        "      | 1 |\n",
        "    Examples: second\n",
        "      | x | y |\n",
        "      | 2 | ok |\n",
        "      | 3 |\n",
    ))?;
    assert!(
        message.contains("Malformed Examples table at line 8: row 3 has 1 columns, expected 2"),
        "the fallback should substantiate the later block's short row: {message}",
    );
    Ok(())
}

#[test]
fn accepts_escaped_pipes_and_no_final_newline() -> Result<(), String> {
    let file = temp_feature(
        "Feature: f\r\n  Scenario Outline: s\r\n    Given <x>\r\n    Examples:\r\n      | x | y |\r\n      | a \\| b | c |",
    )?;
    parse_and_load_feature(file.path()).map_err(|error| error.to_string())?;
    Ok(())
}

#[rstest::rstest]
#[case(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <a>\n",
        "    Examples:\n",
        "      | a | b |\n",
        "\n",
        "      | 1 |\n",
    )
)]
#[case(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <a>\n",
        "    Examples:\n",
        "      | a | b |\n",
        "      # comment\n",
        "      | 1 |\n",
    )
)]
fn reports_a_short_row_after_a_blank_or_comment_line(#[case] source: &str) -> Result<(), String> {
    let message = load_error(source)?;
    assert!(
        message.contains("Malformed Examples table at line 5: row 2 has 1 columns, expected 2"),
        "the fallback should substantiate the row after a blank or comment line: {message}",
    );
    Ok(())
}

#[test]
fn docstring_body_line_with_inline_quotes_keeps_the_parser_error() -> Result<(), String> {
    // The parser accepts the closing fence only when it ends the line, so
    // `x = """y"""` is DocString content, not an early close: the Examples-like
    // rows that follow stay hidden and the unrelated error surfaces.
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <a>\n",
        "      \"\"\"\n",
        "      x = \"\"\"y\"\"\"\n",
        "      Examples:\n",
        "      | a | b |\n",
        "      | 1 |\n",
        "      \"\"\"\n",
        "    And another step\n",
        "      \"\"\"\n",
        "      unclosed\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "the inline fence must not close the DocString early: {message}",
    );
    Ok(())
}

#[test]
fn docstring_content_comment_before_fence_keeps_the_parser_error() -> Result<(), String> {
    // A valid Examples block precedes the DocString. Inside it, `body # """`
    // is consumed as content by the parser's `nl()` rule, so the following
    // Examples-shaped rows stay hidden and the real parse error surfaces.
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <x>\n",
        "    Examples: first\n",
        "      | x |\n",
        "      | 1 |\n",
        "    And another step\n",
        "      \"\"\"\n",
        "      body # \"\"\"\n",
        "      Examples:\n",
        "      | a | b |\n",
        "      | 1 |\n",
        "      \"\"\"\n",
        "    And a third step\n",
        "      \"\"\"\n",
        "      unclosed\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "a comment-bearing body line must not close the DocString: {message}",
    );
    Ok(())
}

#[test]
fn parse_failure_after_an_examples_like_docstring_keeps_the_parser_error() -> Result<(), String> {
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      Examples:\n",
        "      | a | b |\n",
        "      | 1 |\n",
        "      \"\"\"\n",
        "    And another step\n",
        "      \"\"\"\n",
        "      unclosed\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "DocString content must not substantiate an Examples width error: {message}",
    );
    Ok(())
}

#[test]
fn tag_filter_retains_whole_example_records() {
    use crate::parsing::{
        examples::{BlockRow, ExampleBlock, ExampleTable},
        tags::TagExpression,
    };

    fn block(ordinal: usize, cell: &str, tag: &str, label: &str, display: &str) -> ExampleBlock {
        ExampleBlock {
            headers: vec!["plan".into()],
            rows: vec![BlockRow::new(
                vec![cell.into()],
                Some(label.into()),
                display.into(),
                0,
            )],
            tags: vec![tag.into()],
            ordinal,
            line: 0,
            name: None,
        }
    }

    let mut data = ScenarioData {
        name: "Accept the <plan> plan".into(),
        rule_name: None,
        steps: Vec::new(),
        step_lines: Vec::new(),
        // Tags live on the block, so each case is its own block here. A block
        // is retained or dropped whole by the tag filter.
        examples: Some(ExampleTable {
            blocks: vec![
                block(0, "basic", "@slow", "basic", "Accept the basic plan"),
                block(1, "pro", "@fast", "pro", "Accept the pro plan"),
            ],
        }),
        tags: Vec::new(),
        line: 1,
    };

    let expr = TagExpression::parse("@fast").expect("tag expression should parse");
    assert!(
        data.filter_by_tags(&expr),
        "the filter should retain the @fast row"
    );

    let examples = data.examples.expect("filtered examples should remain");
    let rows: Vec<&BlockRow> = examples
        .blocks
        .iter()
        .flat_map(|block| block.rows.iter())
        .collect();
    assert_eq!(rows.len(), 1, "only the matching row should remain");
    let Some(row) = rows.first().copied() else {
        panic!("the filtered examples should retain a row");
    };
    assert_eq!(
        row.as_case().map(|(_, cells)| cells),
        Some(&["pro".to_owned()][..]),
        "the retained values must belong to the matching row"
    );
    assert_eq!(
        row.display_name(),
        "Accept the pro plan",
        "the retained display name must belong to the retained row",
    );
}
