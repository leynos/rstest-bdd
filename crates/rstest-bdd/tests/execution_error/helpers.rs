//! Test fixtures for execution-error formatting coverage.

use std::sync::Arc;

use rstest_bdd::{
    StepError,
    StepKeyword,
    execution::{ExecutionError, MissingFixtureDiagnostic, MissingFixturesDetails},
};

/// Helper to create a Skip error without message.
pub(super) fn skip_without_message() -> ExecutionError { ExecutionError::Skip { message: None } }
/// Helper to create a Skip error with message.
pub(super) fn skip_with_message(msg: &str) -> ExecutionError {
    ExecutionError::Skip {
        message: Some(msg.into()),
    }
}
/// Helper to create a `StepNotFound` error.
pub(super) fn step_not_found() -> ExecutionError {
    ExecutionError::StepNotFound {
        index: 3,
        keyword: StepKeyword::Given,
        text: "a user named Alice".into(),
        feature_path: "features/auth.feature".into(),
        scenario_name: "User login".into(),
    }
}

/// Borrowed form of a `MissingFixtures` fixture, so each scenario is one
/// `const` value rather than a repeated builder call.
struct MissingFixturesSpec {
    step_pattern: &'static str,
    step_location: &'static str,
    required: &'static [&'static str],
    missing: &'static [&'static str],
    missing_requirements: &'static [MissingFixtureDiagnostic],
    available: &'static [&'static str],
    has_suggestion: bool,
    feature_path: &'static str,
    scenario_name: &'static str,
}

const MISSING_FIXTURES: MissingFixturesSpec = MissingFixturesSpec {
    step_pattern: "a database connection",
    step_location: "tests/steps.rs:42",
    required: &["db", "cache"],
    missing: &["db"],
    missing_requirements: &[MissingFixtureDiagnostic {
        name: "db",
        ty: "DbPool",
    }],
    available: &["cache", "config"],
    has_suggestion: false,
    feature_path: "features/db.feature",
    scenario_name: "Database query",
};

const MISSING_HARNESS_FIXTURE: MissingFixturesSpec = MissingFixturesSpec {
    step_pattern: "uses harness context",
    step_location: "tests/steps.rs:9",
    required: &["rstest_bdd_harness_context"],
    missing: &["rstest_bdd_harness_context"],
    missing_requirements: &[MissingFixtureDiagnostic {
        name: "rstest_bdd_harness_context",
        ty: "AppContext",
    }],
    available: &["world"],
    has_suggestion: true,
    feature_path: "features/harness.feature",
    scenario_name: "Harness context",
};

/// Construct a `MissingFixtures` error from a borrowed fixture.
fn make_missing_fixtures(spec: &MissingFixturesSpec) -> ExecutionError {
    ExecutionError::MissingFixtures(Arc::new(MissingFixturesDetails {
        step_pattern: spec.step_pattern.into(),
        step_location: spec.step_location.into(),
        required: spec.required.iter().copied().collect(),
        missing: spec.missing.iter().copied().collect(),
        missing_requirements: spec.missing_requirements.to_vec(),
        available: spec
            .available
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        has_suggestion: spec.has_suggestion,
        feature_path: spec.feature_path.into(),
        scenario_name: spec.scenario_name.into(),
    }))
}

/// Helper to create a `MissingFixtures` error.
pub(super) fn missing_fixtures() -> ExecutionError { make_missing_fixtures(&MISSING_FIXTURES) }

/// Helper to create a `MissingFixtures` error with harness guidance.
pub(super) fn missing_harness_fixture() -> ExecutionError {
    make_missing_fixtures(&MISSING_HARNESS_FIXTURE)
}

/// Helper to create a `HandlerFailed` error.
pub(super) fn handler_failed() -> ExecutionError {
    ExecutionError::HandlerFailed {
        index: 1,
        keyword: StepKeyword::When,
        text: "the user clicks submit".into(),
        error: Arc::new(StepError::ExecutionError {
            pattern: "the user clicks submit".into(),
            function: "click_submit".into(),
            message: "button not found".into(),
        }),
        feature_path: "features/form.feature".into(),
        scenario_name: "Form submission".into(),
    }
}
