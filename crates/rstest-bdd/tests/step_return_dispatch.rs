//! Structural regression tests for type-directed step return dispatch.

use std::{any::type_name_of_val, ops::Deref};

use rstest::rstest;
use rstest_bdd::{
    StepError,
    StepResult,
    skipped,
    step_return::{
        StepReturnNormalize,
        StepReturnOutcome,
        StepReturnProbe,
        StepReturnResultTag,
        StepReturnValueKind,
        StepReturnValueTag,
        StepSkipPayload,
        StepSkipProbe,
    },
};

type Alias<T> = Result<T, &'static str>;
type Inner<T> = Result<T, &'static str>;
type Outer = Inner<u8>;
type Defaulted<T = u8> = Result<T, &'static str>;
type Score = u32;

struct Newtype(Result<u8, &'static str>);

struct DerefResult(Result<u8, &'static str>);

impl Deref for DerefResult {
    type Target = Result<u8, &'static str>;

    fn deref(&self) -> &Self::Target { &self.0 }
}

macro_rules! selected_tag_name {
    ($value:expr) => {{
        let value = $value;
        type_name_of_val(&StepReturnProbe(&value).__rstest_bdd_step_return_kind())
    }};
}

/// Guards invariant 1 of `step_return.rs`: aliases select the inherent Result arm.
fn unit_tag() -> &'static str { selected_tag_name!(()) }

/// Guards invariant 1 of `step_return.rs`: ordinary values select the fallback arm.
fn value_tag() -> &'static str { selected_tag_name!(7_u8) }

/// Guards invariant 1 of `step_return.rs`: value aliases remain values.
fn value_alias_tag() -> &'static str { selected_tag_name!(7 as Score) }

/// Guards invariant 1 of `step_return.rs`: spelled Results select the inherent arm.
fn result_tag() -> &'static str { selected_tag_name!(Ok::<u8, &'static str>(7)) }

/// Guards invariant 1 of `step_return.rs`: `StepResult` aliases select the Result arm.
fn step_result_tag() -> &'static str {
    let value: StepResult<u8, &'static str> = Ok(7);
    selected_tag_name!(value)
}

/// Guards invariant 1 of `step_return.rs`: local Result aliases select the Result arm.
fn alias_tag() -> &'static str {
    let value: Alias<u8> = Ok(7);
    selected_tag_name!(value)
}

/// Guards invariant 1 of `step_return.rs`: nested aliases select the Result arm.
fn nested_alias_tag() -> &'static str {
    let value: Outer = Ok(7);
    selected_tag_name!(value)
}

/// Guards invariant 1 of `step_return.rs`: aliases with defaults select the Result arm.
fn defaulted_alias_tag() -> &'static str {
    let value: Defaulted = Ok(7);
    selected_tag_name!(value)
}

/// Guards invariant 1 of `step_return.rs`: qualified Result aliases select the Result arm.
fn io_result_tag() -> &'static str {
    let value: std::io::Result<()> = Ok(());
    selected_tag_name!(value)
}

/// Guards invariant 1 of `step_return.rs`: references are not dereferenced for dispatch.
fn reference_result_tag() -> &'static str {
    let result = Ok::<u8, &'static str>(7);
    selected_tag_name!(&result)
}

/// Guards invariant 1 of `step_return.rs`: boxed Results remain values.
fn boxed_result_tag() -> &'static str { selected_tag_name!(Box::new(Ok::<u8, &'static str>(7))) }

/// Guards invariant 1 of `step_return.rs`: optional Results remain values.
fn optional_result_tag() -> &'static str { selected_tag_name!(Some(Ok::<u8, &'static str>(7))) }

/// Guards invariant 1 of `step_return.rs`: newtypes around Results remain values.
fn newtype_tag() -> &'static str {
    let value = Newtype(Ok(7));
    assert_eq!(value.0.as_ref().ok(), Some(&7));
    selected_tag_name!(value)
}

/// Guards invariant 1 of `step_return.rs`: deref targets are not followed.
fn deref_result_tag() -> &'static str { selected_tag_name!(DerefResult(Ok(7))) }

/// Verifies that each test return shape selects its expected dispatch tag.
#[rstest]
#[case::unit(unit_tag, type_name_of_val(&StepReturnValueTag))]
#[case::plain_value(value_tag, type_name_of_val(&StepReturnValueTag))]
#[case::value_alias(value_alias_tag, type_name_of_val(&StepReturnValueTag))]
#[case::spelled_result(result_tag, type_name_of_val(&StepReturnResultTag))]
#[case::step_result(step_result_tag, type_name_of_val(&StepReturnResultTag))]
#[case::local_alias(alias_tag, type_name_of_val(&StepReturnResultTag))]
#[case::nested_alias(nested_alias_tag, type_name_of_val(&StepReturnResultTag))]
#[case::defaulted_alias(defaulted_alias_tag, type_name_of_val(&StepReturnResultTag))]
#[case::io_result(io_result_tag, type_name_of_val(&StepReturnResultTag))]
#[case::reference_result(reference_result_tag, type_name_of_val(&StepReturnValueTag))]
#[case::boxed_result(boxed_result_tag, type_name_of_val(&StepReturnValueTag))]
#[case::optional_result(optional_result_tag, type_name_of_val(&StepReturnValueTag))]
#[case::newtype(newtype_tag, type_name_of_val(&StepReturnValueTag))]
#[case::deref_result(deref_result_tag, type_name_of_val(&StepReturnValueTag))]
fn selects_the_expected_tag(
    #[case] selected_tag: fn() -> &'static str,
    #[case] expected_tag: &'static str,
) {
    assert_eq!(selected_tag(), expected_tag);
}

/// Verifies that error normalization retains the `Display` message.
#[test]
fn result_normalization_preserves_display_message() {
    struct Error;

    impl std::fmt::Display for Error {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("display message")
        }
    }

    impl std::fmt::Debug for Error {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("debug message")
        }
    }

    let normalized = StepReturnNormalize::normalize(StepReturnResultTag, Err::<(), _>(Error));
    match normalized {
        StepReturnOutcome::Failure(message) => assert_eq!(
            message, "display message",
            "an Err return must keep the error's Display text",
        ),
        StepReturnOutcome::Continue(_) | StepReturnOutcome::Skip(_) => {
            panic!("an Err return must remain a scenario failure")
        }
    }
}

/// A wrapper-level skip is recognized, and its message survives.
#[test]
fn skip_probe_recognizes_a_returned_step_error_skip() {
    let value: StepResult<()> = skipped("permissions denied");
    assert_eq!(
        StepSkipProbe(&value).__rstest_bdd_skip_payload(),
        Some(Some("permissions denied".to_owned())),
        "a StepError::Skipped result must select the skip payload",
    );
}

/// A skip without a message stays a skip with no message.
#[test]
fn skip_probe_preserves_a_missing_skip_message() {
    let value: StepResult<()> = Err(StepError::Skipped { message: None });
    assert_eq!(
        StepSkipProbe(&value).__rstest_bdd_skip_payload(),
        Some(None),
        "a message-less StepError::Skipped must still select a skip",
    );
}

/// Every other `StepError` variant remains an ordinary failure.
#[test]
fn skip_probe_ignores_other_step_errors() {
    let value: StepResult<()> = Err(StepError::ExecutionError {
        pattern: "a step".to_owned(),
        function: "step".to_owned(),
        message: "assertion failed".to_owned(),
    });
    assert_eq!(
        StepSkipProbe(&value).__rstest_bdd_skip_payload(),
        None,
        "only StepError::Skipped may select a skip",
    );
}

/// Results with a different error type use their own `Display` failure mapping.
#[test]
fn skip_probe_ignores_other_result_error_types() {
    let value: Result<(), &'static str> = Err("boom");
    assert_eq!(
        StepSkipProbe(&value).__rstest_bdd_skip_payload(),
        None,
        "an unrelated error type must not be treated as a skip",
    );
}

/// Non-`Result` values never select a skip.
#[test]
fn skip_probe_ignores_plain_values() {
    let value = 7_u8;
    assert_eq!(
        StepSkipProbe(&value).__rstest_bdd_skip_payload(),
        None,
        "a value return must not be treated as a skip",
    );
}

/// A visible caller trait cannot intercept the inherent skip probe.
#[test]
fn caller_trait_cannot_intercept_the_skip_probe() {
    trait OverrideSkip {
        #[expect(
            clippy::option_option,
            reason = "mirrors the probe API whose method resolution is under test"
        )]
        fn __rstest_bdd_skip_payload(self) -> Option<Option<String>>;
    }

    impl<T: ?Sized> OverrideSkip for StepSkipProbe<'_, T> {
        fn __rstest_bdd_skip_payload(self) -> Option<Option<String>> {
            Some(Some("intercepted".to_owned()))
        }
    }

    let skip: StepResult<()> = skipped("permissions denied");
    assert_eq!(
        OverrideSkip::__rstest_bdd_skip_payload(StepSkipProbe(&skip)),
        Some(Some("intercepted".to_owned())),
        "the caller trait must remain explicitly callable",
    );
    assert_eq!(
        StepSkipProbe(&skip).__rstest_bdd_skip_payload(),
        Some(Some("permissions denied".to_owned())),
        "the inherent skip probe must win over a caller's by-value trait method",
    );

    let ordinary: StepResult<()> = Err(StepError::ExecutionError {
        pattern: "a step".to_owned(),
        function: "step".to_owned(),
        message: "assertion failed".to_owned(),
    });
    assert_eq!(
        StepSkipProbe(&ordinary).__rstest_bdd_skip_payload(),
        None,
        "a caller trait must not turn an ordinary error into a skip",
    );
}

/// The hygienic probe used by generated wrappers ignores caller traits.
#[test]
fn hygienic_probe_ignores_caller_traits() {
    trait OverrideSkip {
        #[expect(
            clippy::option_option,
            reason = "mirrors the probe API whose method resolution is under test"
        )]
        fn __rstest_bdd_skip_payload(self) -> Option<Option<String>>;
    }

    impl<T: ?Sized> OverrideSkip for StepSkipProbe<'_, T> {
        fn __rstest_bdd_skip_payload(self) -> Option<Option<String>> {
            Some(Some("intercepted".to_owned()))
        }
    }

    let skip: StepResult<()> = skipped("permissions denied");
    assert_eq!(
        OverrideSkip::__rstest_bdd_skip_payload(StepSkipProbe(&skip)),
        Some(Some("intercepted".to_owned())),
        "the caller trait must remain explicitly callable",
    );
    assert_eq!(
        rstest_bdd::__rstest_bdd_skip_payload!(skip),
        Some(Some("permissions denied".to_owned())),
        "the hygienic probe must classify a StepError skip",
    );

    let unrelated: Result<(), &'static str> = Err("boom");
    assert_eq!(
        rstest_bdd::__rstest_bdd_skip_payload!(unrelated),
        None,
        "an unrelated error type must not be treated as a skip",
    );

    let plain = 7_u8;
    assert_eq!(
        rstest_bdd::__rstest_bdd_skip_payload!(plain),
        None,
        "a plain value must not be treated as a skip",
    );
}

/// A blanket caller trait cannot intercept a returned skip through the macro.
#[test]
fn hygienic_probe_ignores_blanket_caller_traits() {
    trait OverrideSkip {
        #[expect(
            clippy::option_option,
            reason = "mirrors the probe API whose method resolution is under test"
        )]
        fn __rstest_bdd_skip_payload(self) -> Option<Option<String>>;
    }

    impl<T> OverrideSkip for T {
        fn __rstest_bdd_skip_payload(self) -> Option<Option<String>> {
            Some(Some("intercepted".to_owned()))
        }
    }

    assert_eq!(
        OverrideSkip::__rstest_bdd_skip_payload(7_u8),
        Some(Some("intercepted".to_owned())),
        "the blanket caller trait must remain explicitly callable",
    );

    let skip: StepResult<()> = skipped("permissions denied");
    assert_eq!(
        rstest_bdd::__rstest_bdd_skip_payload!(skip),
        Some(Some("permissions denied".to_owned())),
        "the inherent macro probe must win over a blanket caller trait",
    );
}

/// A successful `StepResult` normalizes to a payload rather than a failure.
#[test]
fn result_normalization_continues_on_success() {
    let normalized = StepReturnNormalize::normalize(StepReturnResultTag, Ok::<_, StepError>(7_u8));
    match normalized {
        StepReturnOutcome::Continue(Some(payload)) => {
            let value = payload.downcast::<u8>().expect("payload should be a u8");
            assert_eq!(*value, 7, "the payload must survive normalization");
        }
        other => panic!("a successful Result must continue with a payload: {other:?}"),
    }
}
