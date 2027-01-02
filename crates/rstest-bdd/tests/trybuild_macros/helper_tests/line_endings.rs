//! Regression tests for CRLF fixture normalization in trybuild staging.

use camino::Utf8Path;
use cap_std::{ambient_authority, fs::Dir};
use gherkin::{Feature, GherkinEnv};
use rstest::rstest;

use crate::text_io::{normalize_line_endings, read_normalized_fixture};

const CLOSING_FENCE_FIXTURE: &str = concat!(
    "Feature: DocString closing fence\n",
    "\n",
    "  Scenario: First closing fence has trailing text\n",
    "    Given a step\n",
    "      \"\"\"json\n",
    "      body\"\"\" trailing\n",
    "      \"\"\"\n",
);

#[rstest]
#[case::lf_is_unchanged("alpha\nbeta\n", "alpha\nbeta\n")]
#[case::crlf_becomes_lf("alpha\r\nbeta\r\n", "alpha\nbeta\n")]
#[case::mixed_line_endings("alpha\r\nbeta\ngamma\r\n", "alpha\nbeta\ngamma\n")]
#[case::lone_carriage_return_is_preserved("alpha\rbeta\n", "alpha\rbeta\n")]
fn crlf_is_folded_to_lf(#[case] input: &str, #[case] expected: &str) {
    assert_eq!(
        normalize_line_endings(input.to_owned()),
        expected,
        "normalization should convert CRLF to LF without touching other bytes"
    );
}

/// The pinned parser counts a `\r` into parse-error columns, so a Windows
/// checkout that converts the LF fixture to CRLF would report `7:8` where the
/// committed snapshot expects `7:9`. Staging must restore the committed LF
/// bytes so the diagnostic matches on every platform.
#[test]
fn crlf_fixture_matches_lf_parse_error() {
    let lf_error = match Feature::parse(CLOSING_FENCE_FIXTURE, GherkinEnv::default()) {
        Ok(_) => panic!("LF fixture should fail to parse"),
        Err(error) => error.to_string(),
    };
    assert!(
        lf_error.starts_with("Error at 7:9:"),
        "LF fixture should report the column pinned by the stderr snapshot: {lf_error}"
    );
    let crlf = CLOSING_FENCE_FIXTURE.replace('\n', "\r\n");
    let raw_crlf_error = match Feature::parse(crlf.as_str(), GherkinEnv::default()) {
        Ok(_) => panic!("CRLF fixture should fail to parse"),
        Err(error) => error.to_string(),
    };
    assert_ne!(
        lf_error, raw_crlf_error,
        "CRLF input should shift the parser's error column before normalization"
    );

    let staged_error = match Feature::parse(normalize_line_endings(crlf), GherkinEnv::default()) {
        Ok(_) => panic!("normalized fixture should still fail to parse"),
        Err(error) => error.to_string(),
    };
    assert_eq!(
        lf_error, staged_error,
        "staged CRLF fixture should produce the same parser error as LF"
    );
}

#[test]
fn normalized_fixture_read_folds_a_crlf_file() {
    let temp_dir = match tempfile::tempdir() {
        Ok(temp_dir) => temp_dir,
        Err(error) => panic!("failed to create temporary directory: {error}"),
    };
    let dir = match Dir::open_ambient_dir(temp_dir.path(), ambient_authority()) {
        Ok(dir) => dir,
        Err(error) => panic!("failed to open temporary directory: {error}"),
    };
    let path = Utf8Path::new("fixture.feature");
    if let Err(error) = dir.write(
        path.as_std_path(),
        CLOSING_FENCE_FIXTURE.replace('\n', "\r\n"),
    ) {
        panic!("failed to write CRLF fixture: {error}");
    }

    let contents = match read_normalized_fixture(&dir, path) {
        Ok(contents) => contents,
        Err(error) => panic!("failed to read normalized fixture: {error}"),
    };
    assert_eq!(
        contents, CLOSING_FENCE_FIXTURE,
        "fixture reads should be CRLF-normalized to the committed LF bytes"
    );
}
