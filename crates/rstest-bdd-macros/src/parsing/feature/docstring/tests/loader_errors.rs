//! `StripError` arm and diagnostic tests for the DocString loader.
//!
//! Each arm the loader can report is driven through `rewrite_source_if_needed`
//! and rendered through the attribute macro's diagnostic boundary, pinning
//! that the message names the feature path and the failure kind. A source the
//! pinned parser accepts cannot make two located annotations collide, so the
//! splice refusal is reached by cloning a background step into a scenario;
//! the parser itself rejects the other malformed shapes before the rewrite.

use camino::Utf8Path;

use super::super::super::{StripError, rewrite_source_if_needed};

/// A `StripError` diagnostic renders the feature path and the failure kind
/// inside the attribute macro's compile-error tokens.
fn docstring_diagnostic_text(path: &Utf8Path, error: &StripError) -> String {
    crate::parsing::feature::io::docstring_diagnostic(path.as_std_path(), error).to_string()
}

/// A source cut after the annotated opener line, with the AST of the full
/// source, reaches the scan-error arm and its diagnostic names the project
/// path and the missing closing fence.
#[test]
fn a_truncated_source_reports_a_locate_error_and_its_diagnostic() {
    let full = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let feature =
        gherkin::Feature::parse(full, gherkin::GherkinEnv::default()).expect("the fixture parses");
    let truncated = "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"json\n      body\n";
    let error = rewrite_source_if_needed(truncated, &feature)
        .expect_err("a source cut before the closing fence must fail to locate");
    assert!(
        matches!(
            &error,
            StripError::Locate {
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

/// A source whose first fence after the annotated opener has trailing text
/// reports the invalid closing fence inside the locate arm.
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
    // the twin whose first fence closes cleanly at the end of the source, so
    // the rewrite scans the original source against that range.
    let twin = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\"\"\"\n",
    );
    let mut feature = gherkin::Feature::parse(twin, gherkin::GherkinEnv::default())
        .expect("the bare twin parses");
    // Extend the scenario and top-level scenario list bounds to the original
    // source length so the trailing text lies inside the step's search range
    // and the scanner sees the first candidate fence followed by non-comment
    // text. `Feature::parse` is not modified: the original source still fails
    // the parser before any rewrite at the macro boundary; only this synthetic
    // AST drives the locate arm.
    if let Some(scenario) = feature.scenarios.first_mut() {
        scenario.span.end = source.len();
    }
    let error = rewrite_source_if_needed(source, &feature)
        .expect_err("the first fence candidate with trailing text must be invalid");
    assert!(
        matches!(
            &error,
            StripError::Locate {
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

/// An AST step span beyond the source end is a mismatch, and its diagnostic
/// names the path and the searched range.
#[test]
fn a_step_span_beyond_the_source_is_reported_as_a_mismatch() {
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
    // range contains only the indentation before the opener and `locate`
    // reports no DocString there.
    let truncated = source
        .split("\"\"\"json")
        .next()
        .expect("the fixture has an annotated opener");
    let error = rewrite_source_if_needed(truncated, &feature)
        .expect_err("spans from another source must not be trusted silently");
    assert!(
        matches!(&error, StripError::LocateMismatch { .. }),
        "a step with no opener in its range must report LocateMismatch, got {error:?}"
    );
    let rendered = docstring_diagnostic_text(Utf8Path::new("mismatch.feature"), &error);
    assert!(
        rendered.contains("failed to normalize DocString annotations")
            && rendered.contains("mismatch.feature")
            && rendered.contains("was not found in the searched range"),
        "the diagnostic must name the path and the search mismatch: {rendered}"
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
    let error = rewrite_source_if_needed(source, &feature)
        .expect_err("an AST DocString with no source opener is a mismatch");
    assert!(
        matches!(&error, StripError::LocateMismatch { .. }),
        "a missing opener must report LocateMismatch, got {error:?}"
    );
}

/// Two located annotations that overlap are refused by the splice, and the
/// diagnostic names the path and the first step.
///
/// A source the pinned parser accepts cannot make two annotations collide:
/// each step's search ends before the next step begins. The refusal is still
/// reachable through the AST: cloning a background step into a scenario gives
/// both containers the same annotated DocString in their search ranges.
#[test]
fn overlapping_annotations_are_refused_by_the_splice() {
    let source = concat!(
        "Feature: f\n",
        "  Background:\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
        "  Scenario: s\n",
    );
    let mut feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .expect("the fixture parses");
    let background_steps = feature
        .background
        .as_ref()
        .map(|background| background.steps.clone())
        .expect("the background is present");
    let step_span = background_steps
        .first()
        .map(|step| step.span)
        .expect("the background has a step");
    let Some(scenario) = feature.scenarios.first_mut() else {
        panic!("the scenario must be present");
    };
    scenario.steps = background_steps;
    let error = rewrite_source_if_needed(source, &feature)
        .expect_err("overlapping annotation removals must be refused");
    assert!(
        matches!(error, StripError::SpliceFailed { step } if step == step_span),
        "the refusal names the first step's span, got {error:?}"
    );
    let rendered = docstring_diagnostic_text(Utf8Path::new("splice.feature"), &error);
    assert!(
        rendered.contains("failed to normalize DocString annotations")
            && rendered.contains("splice.feature")
            && rendered.contains("could not be removed"),
        "the diagnostic must name the path and the splice refusal: {rendered}"
    );
}
