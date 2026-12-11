//! Property tests for the returned-skip marker.
//!
//! `StepSkipProbe` must select a skip only for `Result<T, StepError>` whose
//! error is `StepError::Skipped`, and must preserve the reason unchanged.
//! The generator covers every `StepError` variant and arbitrary messages.

use proptest::prelude::*;
use rstest_bdd::{StepError, StepResult, skipped, step_return::StepSkipProbe};

/// Strategy for short, readable message segments.
fn text() -> impl Strategy<Value = String> { "[a-z][a-z0-9 _-]{0,24}" }

/// Strategy covering every `StepError` variant.
fn any_step_error() -> impl Strategy<Value = StepError> {
    prop_oneof![
        (text(), text(), text()).prop_map(|(name, ty, step)| StepError::MissingFixture {
            name,
            ty,
            step,
        }),
        (text(), text(), text()).prop_map(|(pattern, function, message)| {
            StepError::ExecutionError {
                pattern,
                function,
                message,
            }
        }),
        (text(), text(), text()).prop_map(|(pattern, function, message)| StepError::PanicError {
            pattern,
            function,
            message,
        }),
        prop::option::of(text()).prop_map(|message| StepError::Skipped { message }),
    ]
}

proptest! {
    /// Only a `StepError::Skipped` result selects a skip, message included.
    #[test]
    fn probe_selects_only_the_skipped_variant(error in any_step_error()) {
        let expected = match &error {
            StepError::Skipped { message } => Some(message.clone()),
            _ => None,
        };
        let result: StepResult<()> = Err(error);

        prop_assert_eq!(
            StepSkipProbe(&result).__rstest_bdd_skip_payload(),
            expected,
            "the probe must classify exactly the Skipped variant and preserve its message",
        );
    }

    /// `skipped(reason)` round-trips through the probe for any reason text.
    #[test]
    fn skipped_constructor_round_trips_any_reason(reason in text()) {
        let result: StepResult<()> = skipped(reason.clone());

        prop_assert_eq!(
            StepSkipProbe(&result).__rstest_bdd_skip_payload(),
            Some(Some(reason)),
            "the constructor and probe must preserve the reason unchanged",
        );
    }
}
