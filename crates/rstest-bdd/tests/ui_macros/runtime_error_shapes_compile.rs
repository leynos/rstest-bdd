//! Compile-pass fixture: every released runtime-error shape is nameable and
//! can be destructured field by field from a downstream crate.
//!
//! This is the external twin of the crate's `shape_tests` tripwire. The enums
//! are `#[non_exhaustive]`, so the matches carry the wildcard a downstream
//! crate must write; the struct variants and plain structs are destructured
//! without `..`, which is what makes an added field a compile error for a
//! consumer. A change that made a field private or a variant unmatchable would
//! fail this fixture rather than only the crate's own test build.
//!
//! Each check is an anonymous `const _` item holding a non-capturing closure,
//! as in the in-crate tripwire: the item is compiled even though its value is
//! discarded, so no helper needs an artificial liveness reference.

use rstest_bdd::{
    StepError,
    execution::{ExecutionError, MissingFixturesDetails, StepExecutionRequest},
};

const _: fn(&ExecutionError) -> &'static str = |error| match error {
    ExecutionError::Skip { message: _ } => "skip",
    ExecutionError::StepNotFound {
        index: _,
        keyword: _,
        text: _,
        feature_path: _,
        scenario_name: _,
    } => "step_not_found",
    ExecutionError::StepAmbiguous { message: _ } => "step_ambiguous",
    ExecutionError::MissingFixtures(details) => {
        let MissingFixturesDetails {
            step_pattern: _,
            step_location: _,
            required: _,
            missing: _,
            missing_requirements: _,
            available: _,
            has_suggestion: _,
            feature_path: _,
            scenario_name: _,
        } = details.as_ref();
        "missing_fixtures"
    }
    ExecutionError::HandlerFailed {
        index: _,
        keyword: _,
        text: _,
        error: _,
        feature_path: _,
        scenario_name: _,
    } => "handler_failed",
    _ => "unknown",
};

const _: fn(&StepError) -> &'static str = |error| match error {
    StepError::MissingFixture {
        name: _,
        ty: _,
        step: _,
    } => "missing_fixture",
    StepError::ExecutionError {
        pattern: _,
        function: _,
        message: _,
    } => "execution_error",
    StepError::PanicError {
        pattern: _,
        function: _,
        message: _,
    } => "panic_error",
    StepError::Skipped { message: _ } => "skipped",
    _ => "unknown",
};

const _: fn(&MissingFixturesDetails) -> &'static str = |details: &MissingFixturesDetails| {
    let MissingFixturesDetails {
        step_pattern: _,
        step_location: _,
        required: _,
        missing: _,
        missing_requirements: _,
        available: _,
        has_suggestion: _,
        feature_path: _,
        scenario_name: _,
    } = details;
    "missing_fixtures"
};

const _: for<'a> fn(&StepExecutionRequest<'a>) -> &'static str =
    |request: &StepExecutionRequest<'_>| {
        let StepExecutionRequest {
            index: _,
            keyword: _,
            text: _,
            docstring: _,
            table: _,
            feature_path: _,
            scenario_name: _,
            scope: _,
        } = request;
        "request"
    };

fn main() {}
