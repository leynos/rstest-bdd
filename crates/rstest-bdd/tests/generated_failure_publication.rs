//! The generated scenario body publishes its failure and skip records.
//!
//! The generated code builds its plan through `__macro_support::macro_plan`
//! and records each step through `MacroStepBridge`, then publishes one record
//! through the production conversion. These tests drive real `#[scenario]`
//! generated tests: a step that panics, a fallible step that returns `Err`, and
//! a skip followed by a failing step. Each run drains the reporting collector
//! and checks the published record carries the scenario identity, the failure
//! kind, the failing step's own source line (which proves `macro_plan` carries
//! the step row's line through), and exactly one publication.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::{AtomicBool, Ordering},
};

use rstest_bdd::{
    panic_message,
    reporting::{self, ScenarioRecord, ScenarioStatus},
    runner::FailureKind,
};
use rstest_bdd_macros::{given, scenario, then, when};
use serial_test::serial;

/// The embedded feature file, so the expected line numbers come from the same
/// text the macro parsed, and no test reads the filesystem at run time.
const FEATURE_TEXT: &str = include_str!("features/generated_failure_publication.feature");
/// The feature path the macro records on every generated plan.
const FEATURE_PATH: &str = "tests/features/generated_failure_publication.feature";
/// Scenario name for the step-panic case.
const PANIC_SCENARIO: &str = "A generated step panic publishes one failed record";
/// Scenario name for the fallible-step case.
const FALLIBLE_SCENARIO: &str = "A generated fallible step error publishes one failed record";
/// Scenario name for the skip-then-failing-step case.
const SKIP_SCENARIO: &str = "A generated skip bypasses a later failing step";
/// Skip reason the skipping step returns.
const SKIP_REASON: &str = "generated skip requested";

/// Set by any trailing step that runs, so the driver can reject continuation.
static TRAILING_RAN: AtomicBool = AtomicBool::new(false);

/// Return the one-based line of the first trimmed feature line equal to `needle`.
fn line_of(needle: &str) -> u32 {
    let Some(index) = FEATURE_TEXT.lines().position(|line| line.trim() == needle) else {
        panic!("the embedded feature must contain the line `{needle}`");
    };
    let Ok(line) = u32::try_from(index + 1) else {
        panic!("the embedded feature line `{needle}` does not fit in u32");
    };
    line
}

#[given("a generated passing step runs")]
fn generated_passing_step() {}

#[when("a generated panicking step runs")]
fn generated_panicking_step() {
    panic!("generated panicking step panicked");
}

#[when("a generated fallible step returns an error")]
fn generated_fallible_step() -> Result<(), &'static str> {
    Err("generated fallible step returned an error")
}

#[when("a generated skipping step runs")]
fn generated_skipping_step() {
    rstest_bdd::skip!(SKIP_REASON);
}

#[then("a generated trailing step must not run")]
fn generated_trailing_step_must_not_run() {
    TRAILING_RAN.store(true, Ordering::SeqCst);
    panic!("a trailing generated step ran after a failure");
}

#[then("a generated trailing failing step must not run")]
fn generated_trailing_failing_step_must_not_run() -> Result<(), &'static str> {
    TRAILING_RAN.store(true, Ordering::SeqCst);
    Err("a trailing failing step ran after the skip")
}

#[scenario(
    path = "tests/features/generated_failure_publication.feature",
    name = "A generated step panic publishes one failed record"
)]
#[ignore = "driven by a_panicking_generated_step_publishes_one_failed_record"]
fn panicking_generated_scenario() {}

#[scenario(
    path = "tests/features/generated_failure_publication.feature",
    name = "A generated fallible step error publishes one failed record"
)]
#[ignore = "driven by a_fallible_generated_step_publishes_one_failed_record"]
fn fallible_generated_scenario() {}

#[scenario(
    path = "tests/features/generated_failure_publication.feature",
    name = "A generated skip bypasses a later failing step"
)]
#[ignore = "driven by a_generated_skip_publishes_one_skipped_record"]
fn skipping_generated_scenario() {}

/// Disables the process-wide `fail_on_skipped` policy for one test and
/// restores the ambient policy on drop.
struct FailOnSkippedDisabled;

impl FailOnSkippedDisabled {
    /// Disable `fail_on_skipped` for the guard's lifetime.
    fn new() -> Self {
        rstest_bdd::config::set_fail_on_skipped(false);
        Self
    }
}

impl Drop for FailOnSkippedDisabled {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

/// Drain the published records belonging to one scenario name.
fn records_named(name: &str) -> Vec<ScenarioRecord> {
    reporting::drain()
        .into_iter()
        .filter(|record| record.scenario_name() == name)
        .collect()
}

/// The published facts one generated failure scenario must produce.
#[derive(Clone, Copy)]
struct FailureExpectation {
    /// Scenario name the feature declares.
    name: &'static str,
    /// One-based line of the scenario heading.
    scenario_line: u32,
    /// One-based line of the failing step's row.
    terminal_line: u32,
    /// Expected failure classification.
    kind: FailureKind,
    /// Text the harness panic must carry.
    panic_text: &'static str,
}

/// Assert that `run` fails the harness after publishing one failed record.
fn assert_failure_record(expectation: FailureExpectation, run: impl FnOnce()) {
    let FailureExpectation {
        name,
        scenario_line,
        terminal_line,
        kind,
        panic_text,
    } = expectation;
    let _ = reporting::drain();
    TRAILING_RAN.store(false, Ordering::SeqCst);
    let result = catch_unwind(AssertUnwindSafe(run));
    let Err(payload) = result else {
        panic!("{name}: the generated scenario must fail the harness");
    };
    let message = panic_message(payload.as_ref());
    assert!(
        message.contains(panic_text),
        "{name}: the panic must carry the step error, got {message}",
    );
    assert!(
        !TRAILING_RAN.load(Ordering::SeqCst),
        "{name}: a trailing step must not run after the terminal step",
    );
    let records = records_named(name);
    assert_eq!(
        records.len(),
        1,
        "{name}: the generated run must publish exactly one record",
    );
    let Some(record) = records.first() else {
        panic!("{name}: the published record must exist");
    };
    assert_eq!(
        record.feature_path(),
        FEATURE_PATH,
        "{name}: the record must keep the feature path",
    );
    assert_eq!(
        record.line(),
        Some(scenario_line),
        "{name}: the record must keep the scenario's declared line",
    );
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!(
            "{name}: a failing generated scenario must publish a failure, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.kind(),
        kind,
        "{name}: the failure kind must match the step error",
    );
    assert_eq!(
        details.scenario_path(),
        Some(FEATURE_PATH),
        "{name}: the failure must keep the feature path",
    );
    assert_eq!(
        details.scenario_line(),
        Some(scenario_line),
        "{name}: the failure must keep the scenario's declared line",
    );
    assert_eq!(
        details.terminal_path(),
        Some(FEATURE_PATH),
        "{name}: the terminal coordinate must name the step's document",
    );
    assert_eq!(
        details.terminal_line(),
        Some(terminal_line),
        "{name}: the terminal line must come from the step row's own line",
    );
    assert_eq!(
        details.terminal_column(),
        None,
        "{name}: the generated step rows carry no column",
    );
}

/// A generated scenario whose step panics publishes one `Panic` failure.
#[test]
#[serial(generated_failure_publication)]
fn a_panicking_generated_step_publishes_one_failed_record() {
    assert_failure_record(
        FailureExpectation {
            name: PANIC_SCENARIO,
            scenario_line: line_of("Scenario: A generated step panic publishes one failed record"),
            terminal_line: line_of("When a generated panicking step runs"),
            kind: FailureKind::Panic,
            panic_text: "generated panicking step panicked",
        },
        panicking_generated_scenario,
    );
}

/// A generated scenario whose fallible step returns `Err` publishes one
/// `Assertion` failure.
#[test]
#[serial(generated_failure_publication)]
fn a_fallible_generated_step_publishes_one_failed_record() {
    assert_failure_record(
        FailureExpectation {
            name: FALLIBLE_SCENARIO,
            scenario_line: line_of(
                "Scenario: A generated fallible step error publishes one failed record",
            ),
            terminal_line: line_of("When a generated fallible step returns an error"),
            kind: FailureKind::Assertion,
            panic_text: "generated fallible step returned an error",
        },
        fallible_generated_scenario,
    );
}

/// Assert a generated skip records every later step as bypassed.
#[cfg(feature = "diagnostics")]
fn assert_bypassed_trailing_step(name: &str, scenario_line: u32) {
    let dump = match rstest_bdd::dump_registry() {
        Ok(dump) => dump,
        Err(error) => panic!("{name}: the registry dump must serialize: {error}"),
    };
    let parsed: serde_json::Value = match serde_json::from_str(&dump) {
        Ok(parsed) => parsed,
        Err(error) => panic!("{name}: the registry dump must be JSON: {error}"),
    };
    let Some(bypassed_steps) = parsed
        .get("bypassed_steps")
        .and_then(serde_json::Value::as_array)
    else {
        panic!("{name}: the registry dump must include bypassed_steps");
    };
    let recorded = bypassed_steps.iter().any(|entry| {
        entry
            .get("scenario_name")
            .and_then(serde_json::Value::as_str)
            == Some(name)
            && entry
                .get("scenario_line")
                .and_then(serde_json::Value::as_u64)
                == Some(u64::from(scenario_line))
            && entry.get("pattern").and_then(serde_json::Value::as_str)
                == Some("a generated trailing failing step must not run")
            && entry.get("reason").and_then(serde_json::Value::as_str) == Some(SKIP_REASON)
    });
    assert!(
        recorded,
        "{name}: the step after the skip must be recorded as bypassed with the skip reason",
    );
}

/// Without diagnostics the bypassed records are not exposed.
#[cfg(not(feature = "diagnostics"))]
fn assert_bypassed_trailing_step(_name: &str, _scenario_line: u32) {}

/// A generated skip publishes one skipped record and bypasses the later step.
#[test]
#[serial(generated_failure_publication)]
fn a_generated_skip_publishes_one_skipped_record() {
    let _guard = FailOnSkippedDisabled::new();
    let _ = reporting::drain();
    TRAILING_RAN.store(false, Ordering::SeqCst);
    skipping_generated_scenario();
    assert!(
        !TRAILING_RAN.load(Ordering::SeqCst),
        "{SKIP_SCENARIO}: the failing step after the skip must not run",
    );
    let records = records_named(SKIP_SCENARIO);
    assert_eq!(
        records.len(),
        1,
        "{SKIP_SCENARIO}: the generated run must publish exactly one record",
    );
    let Some(record) = records.first() else {
        panic!("{SKIP_SCENARIO}: the published record must exist");
    };
    let scenario_line = line_of("Scenario: A generated skip bypasses a later failing step");
    let skip_line = line_of("When a generated skipping step runs");
    assert_eq!(
        record.feature_path(),
        FEATURE_PATH,
        "{SKIP_SCENARIO}: the record must keep the feature path",
    );
    assert_eq!(
        record.line(),
        Some(scenario_line),
        "{SKIP_SCENARIO}: the record must keep the scenario's declared line",
    );
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "{SKIP_SCENARIO}: a generated skip must publish a skip, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some(SKIP_REASON),
        "{SKIP_SCENARIO}: the skip must carry the step's message",
    );
    assert!(
        !details.allow_skipped(),
        "{SKIP_SCENARIO}: an untagged plan does not permit skipping",
    );
    assert!(
        !details.forced_failure(),
        "{SKIP_SCENARIO}: a permitted skip is not a forced failure",
    );
    assert_eq!(
        details.terminal_path(),
        Some(FEATURE_PATH),
        "{SKIP_SCENARIO}: the skip must name the skipping step's document",
    );
    assert_eq!(
        details.terminal_line(),
        Some(skip_line),
        "{SKIP_SCENARIO}: the skip must carry the skipping step's own line",
    );
    assert_eq!(
        details.terminal_column(),
        None,
        "{SKIP_SCENARIO}: the generated step rows carry no column",
    );
    assert_bypassed_trailing_step(SKIP_SCENARIO, scenario_line);
}
