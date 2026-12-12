//! Tests for feature parsing utilities.

#[path = "missing_examples_tests.rs"]
mod missing_examples_tests;
#[path = "step_extraction_tests.rs"]
mod step_extraction_tests;
#[path = "support.rs"]
mod support;
#[path = "wildcard_tests.rs"]
mod wildcard_tests;

use gherkin::StepType;
use rstest::rstest;
use support::{FeatureBuilder, StepBuilder};

use super::*;

#[rstest]
#[case(
    "../rstest-bdd/tests/features/macros/does_not_exist.feature",
    "feature file not found"
)]
#[case(
    "../rstest-bdd/tests/features/macros/empty.feature",
    "failed to parse feature file"
)]
#[case("../rstest-bdd/tests/features/macros", "feature path is not a file")]
fn errors_when_feature_fails(#[case] rel_path: &str, #[case] expected_snippet: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel_path);
    let Err(err) = parse_and_load_feature(&path) else {
        panic!("expected failure for feature path: {rel_path}");
    };
    assert!(err.to_string().contains(expected_snippet));
}

#[test]
fn parse_error_names_the_feature_path() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rstest-bdd/tests/features/macros/empty.feature");
    let Err(err) = parse_and_load_feature(&path) else {
        panic!("expected the empty feature to fail parsing");
    };
    let err = err.to_string();
    assert!(
        err.contains("failed to parse feature file"),
        "the diagnostic must keep the parse prefix: {err}"
    );
    assert!(
        err.contains("empty.feature"),
        "the diagnostic must name the feature path: {err}"
    );
}

#[test]
fn read_error_names_the_feature_path() {
    use std::io::Write;

    use tempfile::NamedTempFile;
    let mut tf = NamedTempFile::new().expect("create temp feature");
    tf.write_all(&[0xff, 0xfe]).expect("write invalid UTF-8");
    let path = tf.path().to_owned();
    let Err(err) = parse_and_load_feature(&path) else {
        panic!("expected an unreadable feature to fail");
    };
    let err = err.to_string();
    assert!(
        err.contains("failed to parse feature file"),
        "the diagnostic must keep the parse prefix: {err}"
    );
    // The token stream renders the path as a Rust literal, so a Windows
    // separator appears escaped. Compare against the same rendering.
    let rendered = format!("{path:?}");
    let rendered = rendered.trim_matches('"');
    assert!(
        err.contains(rendered),
        "the diagnostic must name the feature path: {err}"
    );
}

#[cfg(unix)]
#[test]
fn loads_a_symlinked_feature_outside_its_directory() -> std::io::Result<()> {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir()?;
    let source_dir = temp.path().join("features");
    let target_dir = temp.path().join("targets");
    std::fs::create_dir_all(&source_dir)?;
    std::fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("shared.feature");
    std::fs::write(&target, "Feature: shared\n")?;
    let link = source_dir.join("linked.feature");
    symlink(&target, &link)?;

    // The loader resolves the requested path before choosing the directory
    // capability, so a target outside the link's directory is still readable.
    // Removing that resolution makes this call fail instead of returning the
    // target's feature.
    let feature = super::parse_and_load_feature(&link).map_err(|error| {
        std::io::Error::other(format!("the symlinked feature should load: {error}"))
    })?;
    assert_eq!(
        feature.name, "shared",
        "the symlink target's feature must be loaded"
    );
    Ok(())
}

#[cfg(feature = "compile-time-validation")]
#[test]
fn malformed_examples_diagnostic_wins_over_parse_failure() {
    use std::io::Write;

    use tempfile::NamedTempFile;
    let mut tf = NamedTempFile::new().expect("create temp feature");
    tf.write_all(
        concat!(
            "Feature: f\n",
            "  Scenario Outline: s\n",
            "    Given a step <x>\n",
            "      \"\"\"json\n",
            "      unclosed\n",
            "  Examples:\n",
            "    | x | y |\n",
            "    | 1 |\n",
        )
        .as_bytes(),
    )
    .expect("write feature");
    let Err(err) = parse_and_load_feature(tf.path()) else {
        panic!("expected the malformed feature to fail");
    };
    let err = err.to_string();
    assert!(
        err.contains("Malformed Examples table"),
        "the Examples diagnostic must win over the parse error: {err}"
    );
}

#[test]
fn reports_requested_index_and_available_count_on_oob() {
    let feature = FeatureBuilder::new("demo").with_scenario(
        "only",
        vec![StepBuilder::new(StepType::Given, "step").build()],
    );

    let Err(err) = extract_scenario_steps(&feature.build(), Some(2)) else {
        panic!("expected scenario extraction to fail for out of range index");
    };

    let err = err.to_string();
    assert!(
        err.contains("scenario index out of range: 2 (available: 1)"),
        "error should report index and count, got: {err}",
    );
}

#[test]
fn caches_features_by_path() {
    use std::io::Write;

    use tempfile::NamedTempFile;
    super::clear_feature_cache();
    let mut tf = NamedTempFile::new().expect("create temp feature");
    write!(
        tf,
        "Feature: cache
Scenario: demo
  Given step
"
    )
    .expect("write feature");
    let path = tf.path().to_path_buf();
    let first = parse_and_load_feature(&path).expect("first parse");
    // Close deletes the file; cached read must still succeed
    tf.close().expect("close temp feature");
    let second = parse_and_load_feature(&path).expect("cached parse");
    assert_eq!(first.name, second.name, "cached feature name differs");
    assert_eq!(
        first.scenarios.len(),
        second.scenarios.len(),
        "cached feature scenarios differ",
    );
    assert_eq!(
        first.scenarios.iter().map(|s| &s.name).collect::<Vec<_>>(),
        second.scenarios.iter().map(|s| &s.name).collect::<Vec<_>>(),
        "cached feature scenario names differ",
    );
}

#[cfg(feature = "compile-time-validation")]
#[test]
/// `ParsedStep` equality ignores span differences.
fn parsed_step_equality_ignores_span() {
    let a = ParsedStep {
        keyword: crate::StepKeyword::Given,
        text: "step".into(),
        docstring: None,
        table: None,
        #[cfg(feature = "compile-time-validation")]
        span: proc_macro2::Span::call_site(),
    };
    let mut b = a.clone();
    b.span = proc_macro2::Span::mixed_site();
    assert_eq!(a, b, "spans differ but equality should ignore them");

    let c = ParsedStep {
        keyword: crate::StepKeyword::When,
        ..a
    };
    assert_ne!(b, c, "different keywords must not be equal");
}
