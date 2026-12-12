//! The non-unwinding skip marker returned from a fallible step.
//!
//! [`skipped`] constructs `StepError::Skipped`, which generated wrappers map
//! to `StepExecution::Skipped` without a panic. It is the return-value
//! counterpart to the panic-based [`skip!`](crate::skip!) macro.

use crate::{StepError, StepResult};

/// Return a step outcome that asks the scenario to be skipped.
///
/// A step declared to return [`StepResult<T>`] may return this value from
/// anywhere in its body; the generated wrapper converts the error
/// into a skipped scenario without raising a panic. Use it in builds where
/// panics abort, such as `panic = "abort"` test profiles and the Cranelift
/// backend shipped by rustup.
///
/// The reason becomes the scenario's skip message. [`skip!`](crate::skip!)
/// remains the more ergonomic choice where unwinding is available because it
/// also works from helpers whose own return type cannot carry the marker.
///
/// # Errors
///
/// This function always returns [`Err`]: the error is the
/// [`StepError::Skipped`] marker that the generated wrapper interprets as
/// control flow rather than a failure.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{StepError, StepResult, skipped};
///
/// fn permissions() -> StepResult<()> {
///     return skipped("permissions denied");
/// }
///
/// assert!(
///     matches!(
///         permissions(),
///         Err(StepError::Skipped {
///             message: Some(ref message)
///         }) if message == "permissions denied"
///     ),
///     "permissions() must return StepError::Skipped with the expected reason",
/// );
/// ```
pub fn skipped<T>(reason: impl Into<String>) -> StepResult<T> {
    Err(StepError::Skipped {
        message: Some(reason.into()),
    })
}
