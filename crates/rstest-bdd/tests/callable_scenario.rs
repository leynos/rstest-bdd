//! Regression tests for callable scenario emission.
//!
//! The doctest in `src/docs/callable_scenario_example.md` proves that a
//! non-test build can call the generated binding. This test covers the
//! fallible half of the same contract: a body error must reach the caller
//! unchanged rather than being swallowed by a test boundary.

use rstest_bdd_macros::{given, scenario};

/// A distinctive body error the caller can compare for identity.
#[derive(Debug, PartialEq, Eq)]
struct BodyError;

#[given("a callable fallible precondition")]
fn callable_fallible_precondition() {}

#[scenario(
    path = "tests/features/callable_fallible.feature",
    attributes = []
)]
fn callable_body_error() -> Result<(), BodyError> { Err(BodyError) }

#[test]
fn callable_scenario_returns_the_body_error_unchanged() {
    assert_eq!(
        callable_body_error(),
        Err(BodyError),
        "a callable scenario must return the user body's error unchanged"
    );
}
