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
//! Each pattern is installed in an anonymous `const _` item. The item is
//! compiled even though its value is discarded, so the tripwire needs neither a
//! test nor an address-taking reference to keep a helper alive.

use crate::{
    StepError,
    execution::{ExecutionError, MissingFixturesDetails, StepExecutionRequest},
};

/// Match every [`ExecutionError`] variant, destructuring each without `..`.
///
/// A new variant leaves the `match` non-exhaustive (E0004), and a new field on
/// any variant leaves its pattern incomplete (E0027). Both are compile errors,
/// so neither can ship unnoticed.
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
};

/// Match every [`StepError`] variant, destructuring each without `..`.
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
    StepError::DocStringDecode {
        pattern: _,
        function: _,
        decoder: _,
        message: _,
    } => "doc_string_decode",
    StepError::Skipped { message: _ } => "skipped",
};

/// Destructure every field of [`MissingFixturesDetails`] without `..`.
const _: fn(&MissingFixturesDetails) = |details: &MissingFixturesDetails| {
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
};

/// Destructure every field of [`StepExecutionRequest`] without `..`.
///
/// `scope` is named deliberately: it arrived from main's step-library work and
/// is part of the released shape this item must not disturb.
const _: for<'a> fn(&StepExecutionRequest<'a>) = |request: &StepExecutionRequest<'_>| {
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
};
