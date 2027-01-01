//! Regression fixture for raw-exact definitions whose regex rejects their text.
//!
//! Raw exact pattern text is the highest selection class, so lookup accepts a
//! definition whose literal pattern equals the step text even when that
//! pattern's compiled regex does not match the same text. This fixture pins
//! the documented consequence: selection and compile-time validation accept
//! the exact definition, while placeholder extraction and execution fail with
//! a pattern-mismatch error instead of running a different definition.

use rstest_bdd::{
    ExecutionError,
    PlaceholderError,
    StepContext,
    StepError,
    StepKeyword,
    StepScope,
    StepText,
    execution::{StepExecutionRequest, execute_step},
    extract_placeholders,
    find_step_with_metadata_in_scope,
};
use rstest_bdd_macros::given;

/// Pattern whose literal text is also valid step text, but whose regex only
/// matches digit arguments.
const RAW_EXACT_TEXT: &str = "number {n:u32}";

#[given("number {n:u32}")]
fn raw_exact_number(_n: u32) {}

#[test]
fn raw_exact_definition_is_selected_and_fails_placeholder_extraction() {
    let scope = StepScope::global();
    let step =
        find_step_with_metadata_in_scope(scope, StepKeyword::Given, StepText::from(RAW_EXACT_TEXT))
            .expect("raw exact lookup is unambiguous")
            .expect("raw exact definition is registered");

    assert_eq!(
        step.pattern.as_str(),
        RAW_EXACT_TEXT,
        "lookup must select the raw-exact definition"
    );
    assert_eq!(
        extract_placeholders(step.pattern, StepText::from(RAW_EXACT_TEXT)),
        Err(PlaceholderError::PatternMismatch),
        "the typed placeholder regex must reject its own literal pattern text"
    );
}

#[test]
fn raw_exact_execution_reports_the_placeholder_mismatch() {
    let request = StepExecutionRequest {
        scope: StepScope::global(),
        index: 0,
        keyword: StepKeyword::Given,
        text: RAW_EXACT_TEXT,
        docstring: None,
        table: None,
        feature_path: "raw_exact_execution.feature",
        scenario_name: "raw exact execution",
    };
    let Err(error) = execute_step(&request, &mut StepContext::default()) else {
        panic!("a raw-exact definition with a rejecting regex must fail execution")
    };
    let error = match error {
        ExecutionError::HandlerFailed { error, .. } => error,
        other => {
            panic!("placeholder extraction failure must surface as a handler failure: {other:?}")
        }
    };
    let StepError::ExecutionError {
        pattern, message, ..
    } = error.as_ref()
    else {
        panic!("wrapper must report a step execution error: {error:?}");
    };

    assert_eq!(
        pattern, RAW_EXACT_TEXT,
        "the execution error must name the selected raw-exact pattern"
    );
    assert!(
        message.contains("does not match pattern"),
        "the execution error must explain the pattern mismatch: {message}"
    );
}
