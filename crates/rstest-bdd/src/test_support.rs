//! Test support utilities for async step testing.
//!
//! This module provides helpers for testing step implementations across crates.
//! It is gated behind the `test-support` feature to avoid including polling
//! utilities in production builds.

pub use crate::async_step::sync_to_async;
use crate::{PlaceholderSyntaxError, StepExecution, StepFuture, StepPattern, StepPatternError};

/// Poll a step future to completion using a noop waker.
///
/// This helper encapsulates the boilerplate for polling an immediately-ready
/// future in tests. It returns the inner `StepExecution` on success.
///
/// # Panics
///
/// Panics if the future is not immediately ready or if it resolves to an error.
///
/// # Examples
///
/// ```rust
/// use rstest_bdd::{
///     DocStringRef,
///     StepContext,
///     StepExecution,
///     StepFuture,
///     test_support::poll_step_future,
/// };
///
/// fn example_async<'a>(
///     _ctx: &'a mut StepContext<'_>,
///     _text: &str,
///     _docstring: Option<DocStringRef<'_>>,
///     _table: Option<&[&[&str]]>,
/// ) -> StepFuture<'a> {
///     Box::pin(std::future::ready(Ok(StepExecution::from_value(None))))
/// }
///
/// let mut ctx = StepContext::default();
/// let future = example_async(&mut ctx, "test", None, None);
/// let result = poll_step_future(future);
/// assert!(matches!(result, StepExecution::Continue { .. }));
/// ```
pub fn poll_step_future(future: StepFuture<'_>) -> StepExecution {
    let waker = std::task::Waker::noop();
    let mut cx = std::task::Context::from_waker(waker);
    let mut pinned = future;
    match std::pin::Pin::as_mut(&mut pinned).poll(&mut cx) {
        std::task::Poll::Ready(Ok(execution)) => execution,
        std::task::Poll::Ready(Err(e)) => panic!("step future resolved to error: {e:?}"),
        std::task::Poll::Pending => panic!("step future was not immediately ready"),
    }
}

/// Compile a placeholder pattern for integration-test assertions.
///
/// # Panics
///
/// Panics if the pattern fails to compile.
///
/// # Examples
///
/// ```rust
/// use rstest_bdd::{StepText, extract_placeholders, test_support::compiled};
///
/// let pattern = compiled("value {n:u32}");
/// let captures = extract_placeholders(&pattern, StepText::from("value 42"));
/// assert!(captures.is_ok());
/// ```
#[must_use]
pub fn compiled(pattern: &'static str) -> StepPattern {
    let pat = StepPattern::from(pattern);
    if let Err(error) = pat.compile() {
        panic!("failed to compile pattern: {error:?}");
    }
    pat
}

/// Expect a pattern to emit a placeholder syntax error.
///
/// # Panics
///
/// Panics if compilation succeeds or returns another error type.
///
/// # Examples
///
/// ```rust
/// use rstest_bdd::{StepPattern, test_support::expect_placeholder_syntax};
///
/// let error = expect_placeholder_syntax(StepPattern::from("value {n:}"));
/// assert_eq!(error.position, 6);
/// ```
#[expect(
    clippy::needless_pass_by_value,
    reason = "test helper consumes the placeholder pattern by value"
)]
pub fn expect_placeholder_syntax(pat: StepPattern) -> PlaceholderSyntaxError {
    match pat.compile() {
        Err(StepPatternError::PlaceholderSyntax(error)) => error,
        other => panic!("expected PlaceholderSyntax error, got {other:?}"),
    }
}
