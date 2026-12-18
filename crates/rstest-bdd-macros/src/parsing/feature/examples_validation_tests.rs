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
