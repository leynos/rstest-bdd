//! Shared harnesses and expected messages for step-failure context tests.
//!
//! The harnesses catch the deferred scenario panic, check the original
//! `ExecutionError` prefix together with the appended source block, and then
//! panic with a marker so each generated test can use `#[should_panic]`.

use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
};

use rstest_bdd::{
    localization::{ScopedLocalization, strip_directional_isolates},
    panic_message,
};
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use unic_langid::langid;

/// Marker panic used after English assertions pass.
pub(crate) const VERIFIED: &str = "failure context verified";
/// Marker panic used after localized assertions pass.
pub(crate) const LOCALIZED_VERIFIED: &str = "localized failure context verified";

thread_local! {
    static TRAILING_STEP_RAN: Cell<bool> = const { Cell::new(false) };
}

/// Record that the trailing step ran, so a harness can detect continuation
/// after a failing step even if the runner retains only the first error.
pub(crate) fn note_trailing_step_run() { TRAILING_STEP_RAN.with(|ran| ran.set(true)); }

/// Clear the trailing-step record before a scenario request starts.
fn reset_trailing_step_state() { TRAILING_STEP_RAN.with(|ran| ran.set(false)); }

/// Assert that execution stopped at the failing step.
fn assert_trailing_step_did_not_run(scenario: &str) {
    let ran = TRAILING_STEP_RAN.with(Cell::get);
    assert!(
        !ran,
        "execution must stop after `{scenario}` fails, but the trailing step ran",
    );
}

/// Return the full expected English panic for a failure-context scenario.
fn expected_english_message(scenario: &str) -> &'static str {
    match scenario {
        "Handler panic reports its source" => concat!(
            "Step failed at index 1: Given the failure-context step fails - ",
            "Panic in step 'the failure-context step fails', function ",
            "'failure_context_step_fails': failure-context step failed ",
            "(feature: tests/features/failure_context/handler_panic.feature, ",
            "scenario: Handler panic reports its source)",
            "\n  at tests/features/failure_context/handler_panic.feature:4",
            "\n  scenario: Handler panic reports its source",
            "\n  step: * the failure-context step fails",
        ),
        "Feature background failure reports its source" => concat!(
            "Step failed at index 1: Given the failure-context background fails - ",
            "Panic in step 'the failure-context background fails', function ",
            "'failure_context_background_fails': failure-context background failed ",
            "(feature: tests/features/failure_context/background_failure.feature, ",
            "scenario: Feature background failure reports its source)",
            "\n  at tests/features/failure_context/background_failure.feature:4",
            "\n  scenario: Feature background failure reports its source",
            "\n  step: And the failure-context background fails",
        ),
        "Outline failure reports row and step source" => concat!(
            "Step failed at index 1: Given the value 42 is rejected - ",
            "Panic in step 'the value {value} is rejected', function ",
            "'failure_context_value_rejected': value 42 rejected ",
            "(feature: tests/features/failure_context/outline_failure.feature, ",
            "scenario: Outline failure reports row and step source)",
            "\n  at tests/features/failure_context/outline_failure.feature:5",
            "\n  rule: Outline failure rules",
            "\n  scenario: Outline failure reports row and step source",
            "\n  example: value = \"42\"",
            "\n  step: And the value 42 is rejected",
        ),
        other => panic!("unexpected failure-context scenario: {other}"),
    }
}

/// Return the localized French context suffix for the outline failure.
fn expected_french_context(scenario: &str) -> &'static str {
    match scenario {
        "Outline failure reports row and step source" => concat!(
            "\n  à tests/features/failure_context/outline_failure.feature:5",
            "\n  règle : Outline failure rules",
            "\n  scénario : Outline failure reports row and step source",
            "\n  exemple : value = \"42\"",
            "\n  étape : And the value 42 is rejected",
        ),
        other => panic!("unexpected localized failure-context scenario: {other}"),
    }
}

/// Scope a locale on the current thread, panicking with a clear message on failure.
fn scope_locale(language: unic_langid::LanguageIdentifier) -> ScopedLocalization {
    match ScopedLocalization::new(&[language]) {
        Ok(guard) => guard,
        Err(error) => panic!("failed to scope failure-context locale: {error}"),
    }
}

/// Remove Fluent direction markers before comparing rendered text.
fn normalized(message: &str) -> String { strip_directional_isolates(message) }

/// Harness that verifies an English failure message, then signals success.
#[derive(Default)]
pub(crate) struct FailureContextHarness;

impl HarnessAdapter for FailureContextHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        reset_trailing_step_state();
        let _locale = scope_locale(langid!("en-US"));
        let scenario = request.metadata().scenario_name().to_owned();
        let Err(payload) = catch_unwind(AssertUnwindSafe(|| request.run_without_context())) else {
            panic!("scenario `{scenario}` should fail with a step panic");
        };
        assert_trailing_step_did_not_run(&scenario);
        let message = normalized(&panic_message(payload.as_ref()));
        let expected = expected_english_message(&scenario);
        assert_eq!(
            message, expected,
            "the panic must preserve the original error prefix and append the English context block",
        );
        verify_golden_english_block(&scenario, &message);
        panic!("{VERIFIED}");
    }
}

/// Harness that verifies the French failure context, then signals success.
#[derive(Default)]
pub(crate) struct FrenchFailureContextHarness;

impl HarnessAdapter for FrenchFailureContextHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        reset_trailing_step_state();
        let _locale = scope_locale(langid!("fr"));
        let scenario = request.metadata().scenario_name().to_owned();
        let Err(payload) = catch_unwind(AssertUnwindSafe(|| request.run_without_context())) else {
            panic!("scenario `{scenario}` should fail with a step panic");
        };
        assert_trailing_step_did_not_run(&scenario);
        let message = normalized(&panic_message(payload.as_ref()));
        assert!(
            message.starts_with("Étape échouée à l'index 1 :"),
            "the failure prefix must use the scoped French catalogue: {message:?}",
        );
        let expected = expected_french_context(&scenario);
        assert!(
            message.ends_with(expected),
            "the appended context must use the scoped French labels: {message:?}",
        );
        panic!("{LOCALIZED_VERIFIED}");
    }
}

/// Pin the exact English context block against a golden fixture.
///
/// The harness locale is not the process default, so a mutation to an English
/// Fluent template would not be caught by the full-message comparison alone.
/// The golden file is stored under `tests/features/failure_context/` and
/// compared after normalizing the Unicode direction markers and the line
/// endings: a Windows checkout may present the golden file with CRLF while the
/// Fluent output always joins its lines with LF.
fn verify_golden_english_block(scenario: &str, message: &str) {
    let root_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/features/failure_context");
    let Some(root_dir) = root_dir.to_str() else {
        panic!("the failure-context fixture path should be UTF-8");
    };
    let Ok(root) = cap_std::fs::Dir::open_ambient_dir(root_dir, cap_std::ambient_authority())
    else {
        panic!("the failure-context fixture directory should open");
    };
    let file = format!("{}.expected", scenario.replace(' ', "_"));
    let Ok(expected) = root.read_to_string(&file) else {
        panic!("missing golden failure-context fixture {file}");
    };
    assert_eq!(
        strip_directional_isolates(message),
        strip_directional_isolates(&expected.replace("\r\n", "\n"))
            .trim_end()
            .to_owned(),
        "the English failure block must match the golden fixture for `{scenario}`",
    );
}
