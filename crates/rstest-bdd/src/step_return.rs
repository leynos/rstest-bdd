//! Type-directed normalization for macro-generated step return values.
//!
//! This hidden bridge is consumed only by wrappers emitted by
//! `rstest-bdd-macros`. Its inherent `Result` method must remain by-value and
//! keep its exact name: inherent-method precedence makes aliases resolve as
//! `Result` without allowing caller traits to silently reclassify them.
//!
//! A `Result<T, StepError>` whose error is `StepError::Skipped` is a request
//! to skip the scenario, not a failure. [`StepSkipProbe`] recognizes that
//! shape by type identity, using the same inherent-method precedence, so the
//! wrapper can emit [`StepReturnOutcome::Skip`] without a panic and without
//! requiring `Any`, `'static`, `Send` or `Error` bounds on step error types.
//!
//! ## Invariants
//!
//! 1. The inherent and fallback methods must keep the same name. Renaming one silently selects the
//!    remaining arm.
//! 2. The `Result` arm must remain an inherent implementation on `StepReturnProbe<'_, Result<T,
//!    E>>`; a trait implementation is ambiguous with the blanket fallback.
//! 3. Both `StepReturnProbe` and `StepSkipProbe` selector methods must take `self` by value. An
//!    `&self` receiver reopens the autoref probe position that a caller's by-value trait method can
//!    capture before the inherent method.
//! 4. The fallback trait must be implemented for `StepReturnProbe<..>`, not a reference to it.
//! 5. Tags remain zero-sized and unborrowed so the probe borrow ends before normalization moves the
//!    returned value.
//! 6. Normalization remains available only through the path-called sealed `StepReturnNormalize`
//!    trait; method syntax would widen this bridge.
//! 7. [`StepSkipProbe`]'s inherent method must stay on `StepSkipProbe<'_, Result<T, StepError>>`.
//!    Its fallback returns `None`, so any other return shape keeps the ordinary value or failure
//!    mapping.
//!
//! `crates/rstest-bdd/tests/step_return_dispatch.rs` guards these invariants.

use core::{any::Any, fmt::Display};

use crate::StepError;

/// Borrowing probe used to select a step return classification.
pub struct StepReturnProbe<'a, T: ?Sized>(pub &'a T);

/// Tag selected when the probed type is a `Result`.
pub struct StepReturnResultTag;

/// Tag selected when the probed type is not a `Result`.
pub struct StepReturnValueTag;

impl<T, E> StepReturnProbe<'_, Result<T, E>> {
    /// Select the `Result` normalization arm through inherent-method precedence.
    #[must_use]
    pub fn __rstest_bdd_step_return_kind(self) -> StepReturnResultTag { StepReturnResultTag }
}

/// Fallback selector for every value return, including non-dereferenced wrappers.
pub trait StepReturnValueKind {
    /// Select the value normalization arm.
    #[must_use]
    fn __rstest_bdd_step_return_kind(self) -> StepReturnValueTag;
}

impl<T: ?Sized> StepReturnValueKind for StepReturnProbe<'_, T> {
    fn __rstest_bdd_step_return_kind(self) -> StepReturnValueTag { StepReturnValueTag }
}

/// Borrowing probe used to recognize a returned skip request.
pub struct StepSkipProbe<'a, T: ?Sized>(pub &'a T);

impl<T> StepSkipProbe<'_, Result<T, StepError>> {
    /// Return the optional skip message when the result requests a skip.
    ///
    /// Only `StepError::Skipped` selects a skip; every other error variant
    /// keeps the ordinary failure mapping.
    #[must_use]
    pub fn __rstest_bdd_skip_payload(self) -> Option<Option<String>> {
        match self.0 {
            Err(StepError::Skipped { message }) => Some(message.clone()),
            _ => None,
        }
    }
}

/// Fallback selector for every other step return shape.
///
/// The default answer is "not a skip", so values, fallible results with other
/// error types, and non-`Result` wrappers all retain the ordinary mapping.
pub trait StepSkipPayload {
    /// Report that this return value does not request a skip.
    #[must_use]
    fn __rstest_bdd_skip_payload(self) -> Option<Option<String>>
    where
        Self: Sized,
    {
        None
    }
}

impl<T: ?Sized> StepSkipPayload for StepSkipProbe<'_, T> {}

/// What a step's return value asks the wrapper to do.
///
/// Generated wrappers match every variant, so this enum deliberately has no
/// `#[non_exhaustive]` attribute.
#[expect(
    clippy::exhaustive_enums,
    reason = "hidden bridge consumed by generated code that must match every arm"
)]
pub enum StepReturnOutcome {
    /// Continue the scenario with the step's optional payload.
    Continue(Option<Box<dyn Any>>),
    /// Fail the scenario with a rendered error message.
    Failure(String),
    /// Skip the scenario with an optional message.
    Skip(Option<String>),
}

impl core::fmt::Debug for StepReturnOutcome {
    /// Render the outcome without requiring `Debug` on the boxed payload.
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Continue(value) => formatter
                .debug_tuple("Continue")
                .field(&value.is_some())
                .finish(),
            Self::Failure(message) => formatter.debug_tuple("Failure").field(message).finish(),
            Self::Skip(message) => formatter.debug_tuple("Skip").field(message).finish(),
        }
    }
}

/// Error capability required to render a failed `Result` step.
#[diagnostic::on_unimplemented(
    message = "a step's error type `{Self}` must implement `std::fmt::Display`",
    label = "this step returns `Result<_, {Self}>`",
    note = "rstest-bdd renders a step's `Err` through `Display`"
)]
pub trait StepErrorDisplay: Display {}

#[diagnostic::do_not_recommend]
impl<E: Display + ?Sized> StepErrorDisplay for E {}

mod sealed {
    //! Sealed implementation detail for crate-owned dispatch tags.

    /// Seals normalization tags to crate-owned dispatch results.
    pub trait Sealed {}
}

impl sealed::Sealed for StepReturnResultTag {}
impl sealed::Sealed for StepReturnValueTag {}

/// Converts the selected tag and returned value into the wrapper outcome.
pub trait StepReturnNormalize<V>: sealed::Sealed {
    /// Normalize a selected step return into a payload, failure or skip.
    fn normalize(self, value: V) -> StepReturnOutcome;
}

impl<T: Any, E: StepErrorDisplay> StepReturnNormalize<Result<T, E>> for StepReturnResultTag {
    fn normalize(self, value: Result<T, E>) -> StepReturnOutcome {
        match value {
            Ok(value) => StepReturnOutcome::Continue(crate::__rstest_bdd_payload_from_value(value)),
            Err(error) => StepReturnOutcome::Failure(error.to_string()),
        }
    }
}

impl<V: Any> StepReturnNormalize<V> for StepReturnValueTag {
    fn normalize(self, value: V) -> StepReturnOutcome {
        StepReturnOutcome::Continue(crate::__rstest_bdd_payload_from_value(value))
    }
}
