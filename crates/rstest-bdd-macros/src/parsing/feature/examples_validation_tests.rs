//! Integration tests for raw Examples width validation during feature loading.
//!
//! These exercise real `gherkin` parsing through `parse_and_load_feature`, so
//! they prove the validation runs before a feature is cached and in both
//! `compile-time-validation` feature configurations.

use std::io::Write;

use tempfile::NamedTempFile;

use super::parse_and_load_feature;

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
fn rejects_an_oversized_row_in_a_later_block() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rstest-bdd/tests/features/macros/outline_malformed_later_block.feature");
    let Err(tokens) = parse_and_load_feature(&path) else {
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
    #[cfg(feature = "compile-time-validation")]
    assert!(
        message.contains("Malformed Examples table at line 8: row 3 has 1 columns, expected 2"),
        "the fallback should substantiate the later block's short row: {message}",
    );
    #[cfg(not(feature = "compile-time-validation"))]
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "without compile-time-validation the parser error must survive: {message}",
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
    #[cfg(not(feature = "compile-time-validation"))]
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "without compile-time-validation the fallback must not run: {message}",
    );
    #[cfg(feature = "compile-time-validation")]
    assert!(
        message.contains("Malformed Examples table at line 5: row 2 has 1 columns, expected 2"),
        "the fallback should substantiate the row after a blank or comment line: {message}",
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

#[cfg(not(feature = "compile-time-validation"))]
#[test]
fn disabled_feature_keeps_the_parser_error_for_a_short_row() -> Result<(), String> {
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <x>\n",
        "    Examples:\n",
        "      | x | y |\n",
        "      | 1 |\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "without compile-time-validation the fallback must leave the parser error: {message}",
    );
    Ok(())
}

#[test]
fn unsupported_language_directive_keeps_the_parser_error() -> Result<(), String> {
    let message = load_error(concat!(
        "# language: zz-not-a-language\n",
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <x>\n",
        "    Examples:\n",
        "      | x | y |\n",
        "      | 1 |\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "an unsupported language must keep the parser error: {message}",
    );
    Ok(())
}

#[test]
fn localized_headings_do_not_count_as_english_examples() -> Result<(), String> {
    let message = load_error(concat!(
        "# language: fr\n",
        "Fonctionnalité: f\n",
        "  Plan du scénario: s\n",
        "    Soit une étape <x>\n",
        "    Exemples:\n",
        "      | x | y |\n",
        "      | 1 |\n",
        "    Examples:\n",
        "      | x | y |\n",
        "      | 1 |\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "non-English headings leave the fallback inactive: {message}",
    );
    Ok(())
}

#[test]
fn comment_lines_naming_examples_are_lookalikes() -> Result<(), String> {
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <x>\n",
        "    # Examples:\n",
        "    #   | x | y |\n",
        "    #   | 1 |\n",
        "    Examples: real\n",
        "      | x | y |\n",
        "      | 1 | ok |\n",
        "\n",
        "    And a line the parser rejects\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "a commented lookalike must not substantiate a width error: {message}",
    );
    Ok(())
}

#[test]
fn comment_text_inside_a_docstring_does_not_close_it() -> Result<(), String> {
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      Examples:\n",
        "      | a | b |\n",
        "      # not a closing fence \"\"\"\n",
        "      | 1 |\n",
        "      \"\"\"\n",
        "    this line is not a Gherkin step\n",
    ))?;
    assert!(
        message.contains("failed to parse feature file") && !message.contains("Malformed Examples"),
        "a commented docstring line content must not make lookalike rows visible: {message}",
    );
    Ok(())
}

#[rstest::rstest]
#[case("| a \\| b | c |", 2)]
#[case("| a \\| b | # comment | with pipe", 1)]
#[case("||", 1)]
#[case("| a | b | c | # comment | with pipe", 3)]
#[case("|  |  |", 2)]
#[case("| a | # comment | with pipe", 1)]
fn fallback_width_uses_the_shared_escape_aware_scanner(
    #[case] row: &str,
    #[case] expected: usize,
) -> Result<(), String> {
    let scanned = rstest_bdd_patterns::examples::scan_row(row)
        .cell_count()
        .ok_or_else(|| format!("case row must be framed: {row}"))?;
    assert_eq!(
        scanned, expected,
        "shared scanner width for the case row: {row}",
    );
    let source = format!(
        "Feature: f\n  Scenario Outline: s\n    Given <a>\n    Examples:\n      {row}\n      | only |\n",
    );
    let file = temp_feature(&source)?;
    let result = parse_and_load_feature(file.path());
    if expected == 1 {
        if let Err(tokens) = result {
            let message = tokens.to_string();
            assert!(
                !message.contains("Malformed Examples table"),
                "a single-cell header must not substantiate a width error: {message}",
            );
        }
    } else {
        let Err(tokens) = result else {
            panic!("a multi-cell header with a one-cell row must fail to load: {row}");
        };
        let message = tokens.to_string();
        #[cfg(feature = "compile-time-validation")]
        {
            let diagnostic = format!("row 2 has 1 columns, expected {expected}");
            assert!(
                message.contains(&diagnostic),
                "fallback should count the scanner width {expected}: {message}",
            );
        }
        #[cfg(not(feature = "compile-time-validation"))]
        assert!(
            message.contains("failed to parse feature file")
                && !message.contains("Malformed Examples table"),
            "without compile-time-validation the parser error survives: {message}",
        );
    }
    Ok(())
}

#[test]
fn ambiguous_malformed_blocks_leave_the_parser_error() -> Result<(), String> {
    let message = load_error(concat!(
        "Feature: f\n",
        "  Scenario Outline: s\n",
        "    Given a step <x>\n",
        "    Examples: first\n",
        "      | x | y |\n",
        "      | 1 |\n",
        "    Examples: second\n",
        "      | x | y |\n",
        "      | 2 |\n",
    ))?;
    #[cfg(feature = "compile-time-validation")]
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "two malformed blocks are ambiguous and must keep the parser error: {message}",
    );
    #[cfg(not(feature = "compile-time-validation"))]
    assert!(
        message.contains("failed to parse feature file")
            && !message.contains("Malformed Examples table"),
        "without compile-time-validation the parser error survives: {message}",
    );
    Ok(())
}
