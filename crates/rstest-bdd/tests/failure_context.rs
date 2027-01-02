//! Integration coverage for source context on deferred step-failure panics.
//!
//! The generated step loops append a localized block naming the failing
//! step's line, owning rule and scenario, outline example values, and authored
//! keyword and executed text. The harnesses assert the full message, including
//! the unchanged `ExecutionError` prefix, for a handler panic, a feature
//! background failure, an outline failure, and a scoped French locale.

#[path = "common/failure_context_support.rs"]
mod failure_context_support;

use failure_context_support::{
    DecodeContextHarness,
    FailureContextHarness,
    FrenchFailureContextHarness,
    note_trailing_step_run,
};
use rstest_bdd_macros::{given, scenario, then};

#[given("the failure-context fixture is ready")]
fn failure_context_ready() {}

#[given("the failure-context step fails")]
fn failure_context_step_fails() {
    panic!("failure-context step failed");
}

#[given("the failure-context background fails")]
fn failure_context_background_fails() {
    panic!("failure-context background failed");
}

#[given("the value {value} is rejected")]
fn failure_context_value_rejected(value: String) {
    panic!("value {value} rejected");
}

fn reject_docstring(document: rstest_bdd::DocStringRef<'_>) -> Result<u32, String> {
    let _ = document.content();
    Err("decoded value rejected".to_owned())
}

#[given("the failure-context value is decoded")]
fn failure_context_value_decoded(#[docstring(with = reject_docstring)] value: u32) {
    let _ = value;
}

#[then("a trailing failure-context step must not run")]
fn failure_context_trailing_step_must_not_run() {
    note_trailing_step_run();
    panic!("a trailing failure-context step ran after the failure");
}

#[scenario(
    path = "tests/features/failure_context/handler_panic.feature",
    name = "Handler panic reports its source",
    harness = FailureContextHarness
)]
#[should_panic(expected = "failure context verified")]
fn handler_panic_reports_source() {}

#[scenario(
    path = "tests/features/failure_context/docstring_decode.feature",
    name = "Decoder failure reports step and doc string lines",
    harness = DecodeContextHarness
)]
#[should_panic(expected = "failure context verified")]
fn decoder_failure_reports_step_and_docstring_lines() {}

#[scenario(
    path = "tests/features/failure_context/background_failure.feature",
    name = "Feature background failure reports its source",
    harness = FailureContextHarness
)]
#[should_panic(expected = "failure context verified")]
fn background_failure_reports_source() {}

#[scenario(
    path = "tests/features/failure_context/outline_failure.feature",
    name = "Outline failure reports row and step source",
    harness = FailureContextHarness
)]
#[should_panic(expected = "failure context verified")]
fn outline_failure_reports_row_and_source(value: &'static str) {
    assert_eq!(
        value, "42",
        "the outline must run the retained row after skipping the empty row",
    );
}

#[scenario(
    path = "tests/features/failure_context/outline_failure.feature",
    name = "Outline failure reports row and step source",
    harness = FrenchFailureContextHarness
)]
#[should_panic(expected = "localized failure context verified")]
fn outline_failure_reports_localized_context(value: &'static str) {
    assert_eq!(
        value, "42",
        "the localized outline must run the retained row after skipping the empty row",
    );
}
