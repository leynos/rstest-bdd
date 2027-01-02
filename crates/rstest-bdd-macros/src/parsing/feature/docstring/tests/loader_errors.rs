//! `LowerError` arm and diagnostic tests for the DocString lowering loader.
//!
//! Each arm the loader can report is driven through `lower_feature_docstrings`
//! and rendered through the attribute macro's diagnostic boundary, pinning
//! that the message names the feature path and the failure kind. The pinned
//! parser accepts every syntactically valid source, so the disagreement arms
//! are reached with an AST and a source that intentionally drift apart.

use camino::Utf8Path;

use super::super::super::{LowerError, lower_feature_docstrings};

/// Render a `LowerError` through the attribute macro's diagnostic boundary.
fn docstring_diagnostic_text(path: &Utf8Path, error: &LowerError) -> String {
    crate::parsing::feature::io::docstring_diagnostic(path.as_std_path(), error).to_string()
}

/// A source cut before the closing fence reaches the locate-error arm, and
/// its diagnostic names the project path and the missing closing fence.
#[test]
fn a_truncated_source_reports_a_locate_error_and_its_diagnostic() {
    let twin = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\"\"\"\n",
    );
    let feature =
        gherkin::Feature::parse(twin, gherkin::GherkinEnv::default()).expect("the fixture parses");
    let truncated = "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"json\n      body";
    let error = lower_feature_docstrings(&feature, truncated)
        .expect_err("a source cut before the closing fence must fail to locate");
    assert!(
        matches!(
            &error,
            LowerError::Locate {
                error: rstest_bdd_patterns::docstring::DocStringScanError::MissingClosingFence { .. },
                ..
            }
        ),
        "a truncated source must report Locate wrapping MissingClosingFence, got {error:?}"
    );
    let path = Utf8Path::new("truncated.feature");
    let rendered = docstring_diagnostic_text(path, &error);
    assert!(
        rendered.contains("failed to normalize DocString annotations")
            && rendered.contains("truncated.feature")
            && rendered.contains("no closing fence"),
        "the diagnostic must name the path and the scan failure: {rendered}"
    );
}

/// A source whose first fence after the opener has trailing text reports the
/// invalid closing fence inside the locate arm.
#[test]
fn a_trailing_text_closer_reports_a_locate_error() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\"\"\" trailing\n",
        "      \"\"\"\n",
    );
    // The fixture is rejected by the parser as a whole; the AST is taken from
    // the twin whose first fence closes cleanly at the end of the source, then
    // its scenario bound is extended to the original source length so the
    // trailing text lies inside the step's search range.
    let twin = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\"\"\"\n",
    );
    let mut feature = gherkin::Feature::parse(twin, gherkin::GherkinEnv::default())
        .expect("the bare twin parses");
    if let Some(scenario) = feature.scenarios.first_mut() {
        scenario.span.end = source.len();
    }
    let error = lower_feature_docstrings(&feature, source)
        .expect_err("the first fence candidate with trailing text must be invalid");
    assert!(
        matches!(
            &error,
            LowerError::Locate {
                error: rstest_bdd_patterns::docstring::DocStringScanError::InvalidClosingFence { .. },
                ..
            }
        ),
        "trailing text after the first fence must report Locate wrapping InvalidClosingFence, got {error:?}"
    );
    let rendered = docstring_diagnostic_text(Utf8Path::new("trailing.feature"), &error);
    assert!(
        rendered.contains("trailing.feature") && rendered.contains("not followed by a line ending"),
        "the diagnostic must name the path and the invalid closing fence: {rendered}"
    );
}

/// A step whose AST reports a DocString, but whose bounded range is empty,
/// must report the disagreement instead of an empty result.
#[test]
fn an_ast_docstring_without_a_source_opener_is_reported_as_a_mismatch() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .expect("the fixture parses");
    // Cut the source directly after the step directive, so the AST-derived
    // range holds only the directive line and nothing opens a DocString.
    let truncated = source
        .split("      \"\"\"json")
        .next()
        .expect("the fixture has an annotated opener");
    let error = lower_feature_docstrings(&feature, truncated)
        .expect_err("spans from another source must not be trusted silently");
    assert!(
        matches!(&error, LowerError::Mismatch { .. }),
        "a step with no opener in its range must report Mismatch, got {error:?}"
    );
    let rendered = docstring_diagnostic_text(Utf8Path::new("mismatch.feature"), &error);
    assert!(
        rendered.contains("failed to normalize DocString annotations")
            && rendered.contains("mismatch.feature")
            && rendered.contains("was not found in the searched range"),
        "the diagnostic must name the path and the search mismatch: {rendered}"
    );
}

/// A step whose AST reports a DocString, but whose search range ends before
/// any opening line, also reports the disagreement.
#[test]
fn an_ast_docstring_without_a_trailing_line_is_reported_as_a_mismatch() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let mut feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .expect("the fixture parses");
    let step_end = feature
        .scenarios
        .first()
        .and_then(|scenario| scenario.steps.first())
        .map(|step| step.span.end)
        .expect("the fixture step must be present");
    let Some(scenario) = feature.scenarios.first_mut() else {
        panic!("the fixture scenario must be present");
    };
    scenario.span.end = step_end;
    let error = lower_feature_docstrings(&feature, source)
        .expect_err("an AST DocString with no opener in range is a mismatch");
    assert!(
        matches!(&error, LowerError::Mismatch { .. }),
        "a missing opener must report Mismatch, got {error:?}"
    );
}
