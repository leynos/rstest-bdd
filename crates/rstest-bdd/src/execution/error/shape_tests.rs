//! A compile-time tripwire over the runtime error shape.
//!
//! ADR-0018 forbids the parser-neutral runner from extending the runtime error
//! types with frontend coordinates, and 13.1.2 must not do it either. A test
//! that merely *reads* an error cannot notice a new field; an exhaustive
//! destructuring can. Every pattern below names each field it covers, so adding
//! a variant or a field to [`ExecutionError`], [`StepError`],
//! [`MissingFixturesDetails`], or [`StepExecutionRequest`] stops this crate's
//! build until the new shape is considered.
//!
//! `#[non_exhaustive]` does not help here: it restricts downstream matching,
//! not matching inside the defining crate. These patterns are checked no matter
//! what the attribute says, which is exactly why the tripwire is a source
//! pattern rather than a runtime assertion.
//!
//! The module lives under `execution/` because that module owns the types. The
//! functions are the tripwire; the single test that takes their addresses is
//! what keeps the compiler from reporting them as dead code.

use crate::{
    StepError,
    execution::{ExecutionError, MissingFixturesDetails, StepExecutionRequest},
};

/// Match every [`ExecutionError`] variant, destructuring each without `..`.
///
/// A new variant leaves the `match` non-exhaustive (E0004), and a new field on
/// any variant leaves its pattern incomplete (E0027). Both are compile errors,
/// so neither can ship unnoticed.
fn execution_error_shape(error: &ExecutionError) -> &'static str {
    match error {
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
            missing_fixtures_shape(details);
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
    }
}

/// Match every [`StepError`] variant, destructuring each without `..`.
fn step_error_shape(error: &StepError) -> &'static str {
    match error {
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
    }
}

/// Destructure every field of [`MissingFixturesDetails`] without `..`.
fn missing_fixtures_shape(details: &MissingFixturesDetails) {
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
}

/// Destructure every field of [`StepExecutionRequest`] without `..`.
///
/// `scope` is named deliberately: it arrived from main's step-library work and
/// is part of the released shape this item must not disturb.
fn step_execution_request_shape(request: &StepExecutionRequest<'_>) {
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
}

/// Take each tripwire function's address so none is dead code.
///
/// The assertion is the compilation of the functions above, not this test's
/// body. Taking the addresses is the shortest way to make the compiler check
/// them without inventing values for five error variants in a test that would
/// then assert nothing about them.
#[test]
fn the_runtime_error_shape_is_pinned() {
    let _ = execution_error_shape as fn(&ExecutionError) -> &'static str;
    let _ = step_error_shape as fn(&StepError) -> &'static str;
    let _ = missing_fixtures_shape as fn(&MissingFixturesDetails);
    let _ = step_execution_request_shape as for<'a> fn(&StepExecutionRequest<'a>);
}
