//! Regression: a caller's blanket trait cannot intercept a returned skip.
//!
//! The generated step wrapper asks the type-directed probe whether a return
//! value is a skip. A caller trait implemented for every type could otherwise
//! supply a competing method. The probe's inherent method must still win, so a
//! returned skip keeps its genuine reason through the generated wrapper.
//!
//! The other return shapes cannot be silently misclassified either: with a
//! same-named blanket trait in scope they fail to compile with E0034, which the
//! `step_return` module documents with `compile_fail` examples.

use rstest_bdd::{
    StepResult,
    reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports},
    skipped,
};
use rstest_bdd_macros::{given, scenario};
use serial_test::serial;

/// An adversarial caller trait that would prefer its own classification.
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

/// Requests a skip through the step's return value.
#[given("a step returns a skip on demand")]
fn step_returns_skip_on_demand() -> StepResult<()> { skipped("permissions denied") }

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "a step returns a skip"
)]
#[serial(skip_probe_caller_trait)]
fn blanket_trait_cannot_intercept_a_returned_skip() {}

/// Drain the collector and return its single record, or explain what arrived.
fn only_record(context: &str) -> Result<ScenarioRecord, String> {
    let records = drain_reports();
    let [record] = records.as_slice() else {
        return Err(format!(
            "{context}: expected exactly one scenario record, got {}",
            records.len()
        ));
    };
    Ok(record.clone())
}

/// The generated wrapper classifies the skip before the caller trait applies.
#[test]
#[serial(skip_probe_caller_trait)]
fn generated_wrapper_keeps_the_genuine_skip_reason() {
    // The trait is genuinely in scope and callable; it just must not win.
    assert_eq!(
        OverrideSkip::__rstest_bdd_skip_payload(7_u8),
        Some(Some("intercepted".to_owned())),
        "the blanket caller trait must remain explicitly callable",
    );

    let _ = drain_reports();
    blanket_trait_cannot_intercept_a_returned_skip();
    let record = only_record("caller-trait returned skip").expect("one record");
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "caller-trait returned skip: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some("permissions denied"),
        "the generated wrapper must keep the step's genuine skip reason",
    );
    assert!(
        details.allow_skipped(),
        "the @allow_skipped tag must be honoured for a returned skip",
    );
}
