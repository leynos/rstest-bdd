//! Error types for step execution failures in BDD scenarios.
//!
//! This module defines the [`ExecutionError`] hierarchy used during BDD step
//! execution. These errors are produced by the [`execute_step`] function and
//! propagate through the generated scenario code to provide structured failure
//! information.
//!
//! # Error Hierarchy
//!
//! The [`ExecutionError`] enum distinguishes between control flow signals and
//! genuine failures:
//!
//! | Variant | Source | Typical Cause |
//! |---------|--------|---------------|
//! | [`Skip`][ExecutionError::Skip] | Step handler calls `rstest_bdd::skip!()` | Incomplete implementation, conditional logic |
//! | [`StepNotFound`][ExecutionError::StepNotFound] | Registry lookup failure | Missing step definition (direct API use only) |
//! | [`MissingFixtures`][ExecutionError::MissingFixtures] | Fixture validation | Required fixture not in context |
//! | [`HandlerFailed`][ExecutionError::HandlerFailed] | Step handler returns a non-skip `Err` | Assertion failure, runtime error |
//!
//! # Relationship to `StepKeyword`
//!
//! Several variants include [`StepKeyword`] to identify which Gherkin keyword
//! (Given, When, Then, And, But, or star) triggered the error. This context
//! helps locate failures in feature files.
//!
//! # Arc Usage
//!
//! The [`ExecutionError::MissingFixtures`] variant wraps its details in [`Arc`] to keep the
//! `Result<T, ExecutionError>` type compact. This avoids inflating the size of
//! `Ok` variants with rarely-needed diagnostic data. Access the details through
//! pattern matching or the [`MissingFixturesDetails`] struct.
//!
//! # Matching and Inspection
//!
//! Use [`is_skip()`][ExecutionError::is_skip] to distinguish control flow from
//! failures:
//!
//! ```
//! use rstest_bdd::execution::ExecutionError;
//!
//! fn handle_result(error: &ExecutionError) {
//!     if error.is_skip() {
//!         // Mark scenario as skipped, not failed
//!         println!("Skipped: {:?}", error.skip_message());
//!     } else {
//!         // Treat as test failure
//!         panic!("{error}");
//!     }
//! }
//! ```
//!
//! For detailed inspection, pattern match on the variants:
//!
//! ```
//! use rstest_bdd::execution::ExecutionError;
//!
//! fn inspect_error(error: &ExecutionError) {
//!     match error {
//!         ExecutionError::Skip { message } => {
//!             println!("Skip reason: {message:?}");
//!         }
//!         ExecutionError::StepNotFound { keyword, text, .. } => {
//!             println!("No step matches '{} {text}'", keyword.as_str());
//!         }
//!         ExecutionError::MissingFixtures(details) => {
//!             println!("Missing: {:?}", details.missing);
//!         }
//!         ExecutionError::HandlerFailed { error, .. } => {
//!             println!("Handler error: {error}");
//!         }
//!         _ => println!("Unknown error variant"),
//!     }
//! }
//! ```
//!
//! # Propagation and Logging
//!
//! Generated scenario code calls [`execute_step`] for each step and checks the
//! result. Skip errors are extracted via `__rstest_bdd_extract_skip_message`
//! and recorded for reporting. Non-skip errors cause an immediate panic with
//! the [`Display`] output, which includes localized messages via the i18n
//! system.
//!
//! Callers using the step registry directly should:
//!
//! 1. Check [`is_skip()`][ExecutionError::is_skip] to separate skips from failures
//! 2. Use [`skip_message()`][ExecutionError::skip_message] to extract optional skip reasons
//! 3. Use [`Display`] or [`format_with_loader()`][ExecutionError::format_with_loader] for
//!    user-facing messages
//! 4. Access [`std::error::Error::source()`] on `HandlerFailed` to inspect the underlying
//!    [`StepError`]
//!
//! [`execute_step`]: crate::execution::execute_step
//! [`Display`]: std::fmt::Display

use std::sync::Arc;

use crate::{FixtureRequirement, StepError, StepKeyword};

mod format;

#[cfg(test)]
mod shape_tests;

/// Diagnostic details for one missing fixture request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingFixtureDiagnostic {
    /// Fixture name requested by the step.
    pub name: &'static str,
    /// Rust type requested by the step.
    pub ty: &'static str,
}

impl From<FixtureRequirement> for MissingFixtureDiagnostic {
    fn from(requirement: FixtureRequirement) -> Self {
        Self {
            name: requirement.name,
            ty: requirement.ty,
        }
    }
}

/// Error type for step execution failures.
///
/// This enum captures all failure modes during step execution, distinguishing
/// between control flow signals (skip requests) and actual errors (missing steps,
/// fixture validation failures, handler errors).
///
/// # Variants
///
/// - [`Skip`][Self::Skip]: Control flow signal indicating the step requested skipping. This is not
///   an error condition but a deliberate execution path.
/// - [`StepNotFound`][Self::StepNotFound]: The step pattern was not found in the registry.
/// - [`MissingFixtures`][Self::MissingFixtures]: Required fixtures were not available in the
///   context.
/// - [`HandlerFailed`][Self::HandlerFailed]: The step handler returned an error.
///
/// # Examples
///
/// ```
/// use rstest_bdd::execution::ExecutionError;
///
/// let error = ExecutionError::Skip {
///     message: Some("not implemented yet".into()),
/// };
/// assert!(error.is_skip());
/// assert_eq!(error.skip_message(), Some("not implemented yet"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExecutionError {
    /// Step requested to skip execution.
    Skip {
        /// Optional message explaining why the step was skipped.
        message: Option<String>,
    },
    /// Step pattern not found in the registry.
    StepNotFound {
        /// Zero-based step index.
        index: usize,
        /// The step keyword (Given, When, Then, etc.).
        keyword: StepKeyword,
        /// The step text that was not found.
        text: String,
        /// Path to the feature file.
        feature_path: String,
        /// Name of the scenario.
        scenario_name: String,
    },
    /// More than one equally-specific step matched the selected libraries.
    StepAmbiguous {
        /// Fully contextual ambiguity diagnostic.
        message: String,
    },
    /// Required fixtures missing from context.
    ///
    /// The details are wrapped in `Arc` to reduce the size of `Result<T, ExecutionError>`.
    MissingFixtures(Arc<MissingFixturesDetails>),
    /// Step handler returned an error.
    HandlerFailed {
        /// Zero-based step index.
        index: usize,
        /// The step keyword (Given, When, Then, etc.).
        keyword: StepKeyword,
        /// The step text.
        text: String,
        /// The error returned by the handler, wrapped in Arc for Clone.
        error: Arc<StepError>,
        /// Path to the feature file.
        feature_path: String,
        /// Name of the scenario.
        scenario_name: String,
    },
}

/// Details about missing fixture errors.
///
/// This struct is separated from `ExecutionError::MissingFixtures` to allow
/// wrapping in `Arc`, reducing the overall size of `Result<T, ExecutionError>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFixturesDetails {
    /// The step definition's pattern (e.g., `"a user named {name}"`).
    pub step_pattern: String,
    /// Source location of the step definition (`file:line`).
    pub step_location: String,
    /// List of all required fixture names.
    pub required: Vec<&'static str>,
    /// List of missing fixture names.
    pub missing: Vec<&'static str>,
    /// List of missing fixture requests with their expected Rust types.
    pub missing_requirements: Vec<MissingFixtureDiagnostic>,
    /// List of available fixture names in the context.
    pub available: Vec<String>,
    /// Whether this missing fixture set should show harness-context guidance.
    pub has_suggestion: bool,
    /// Path to the feature file.
    ///
    /// Manifest-relative within the consuming crate's manifest directory;
    /// absolute otherwise (`ExecPlan` 10.3.3 Decision D3).
    pub feature_path: String,
    /// Name of the scenario.
    pub scenario_name: String,
}

impl ExecutionError {
    /// Returns `true` if this error represents a skip request.
    ///
    /// Skip requests are control flow signals, not actual errors. Use this
    /// method to distinguish between errors that should fail a test and
    /// skip signals that should mark the test as skipped.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::execution::ExecutionError;
    ///
    /// let skip = ExecutionError::Skip { message: None };
    /// assert!(skip.is_skip());
    ///
    /// let not_found = ExecutionError::StepNotFound {
    ///     index: 0,
    ///     keyword: rstest_bdd::StepKeyword::Given,
    ///     text: "missing".into(),
    ///     feature_path: "test.feature".into(),
    ///     scenario_name: "test".into(),
    /// };
    /// assert!(!not_found.is_skip());
    /// ```
    #[must_use]
    pub fn is_skip(&self) -> bool { matches!(self, Self::Skip { .. }) }

    /// Returns the skip message if this is a skip error.
    ///
    /// Returns `None` if this is not a skip error, or if the skip has no
    /// message.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::execution::ExecutionError;
    ///
    /// let skip_with_msg = ExecutionError::Skip {
    ///     message: Some("reason".into()),
    /// };
    /// assert_eq!(skip_with_msg.skip_message(), Some("reason"));
    ///
    /// let skip_no_msg = ExecutionError::Skip { message: None };
    /// assert_eq!(skip_no_msg.skip_message(), None);
    ///
    /// let not_skip = ExecutionError::StepNotFound {
    ///     index: 0,
    ///     keyword: rstest_bdd::StepKeyword::Given,
    ///     text: "missing".into(),
    ///     feature_path: "test.feature".into(),
    ///     scenario_name: "test".into(),
    /// };
    /// assert_eq!(not_skip.skip_message(), None);
    /// ```
    #[must_use]
    pub fn skip_message(&self) -> Option<&str> {
        match self {
            Self::Skip { message } => message.as_deref(),
            _ => None,
        }
    }
}

impl MissingFixturesDetails {
    /// Format the typed missing-fixture requirements for diagnostics.
    fn format_missing_requirements(&self) -> String {
        self.missing_requirements
            .iter()
            .map(|requirement| format!("{}: {}", requirement.name, requirement.ty))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl std::fmt::Display for ExecutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message =
            crate::localization::render_or_fallback(|loader| self.format_with_loader(loader));
        f.write_str(&message)
    }
}

impl std::error::Error for ExecutionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::HandlerFailed { error, .. } => Some(error.as_ref()),
            _ => None,
        }
    }
}
