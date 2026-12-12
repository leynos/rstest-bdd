//! Behavioural coverage for the skip routes that do not unwind.
//!
//! `skip!` records a skip through a panic payload caught by `catch_unwind`;
//! the precondition and returned-skip routes here do not. This file is run by
//! `make test-skip-abort`, so it must contain no `#[should_panic]`, no
//! `catch_unwind`, and no deliberate panic; `abort_profile_is_active` proves
//! the override via `--include-ignored`. The untagged, policy-off cases live
//! in the companion `skip_without_unwinding_untagged.rs` binary.

use std::sync::atomic::{AtomicBool, Ordering};

use rstest::fixture;
use rstest_bdd::{
    StepResult,
    reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports},
    skipped,
};
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use rstest_bdd_macros::{given, scenario};
use serial_test::serial;

/// Set when the passing-precondition scenario reaches its step.
static STEP_RAN: AtomicBool = AtomicBool::new(false);

/// Set when the tracking harness's adapter is constructed.
static HARNESS_CONSTRUCTED: AtomicBool = AtomicBool::new(false);

/// A harness that records whether the adapter was constructed.
struct InitTrackingHarness;

impl Default for InitTrackingHarness {
    fn default() -> Self {
        HARNESS_CONSTRUCTED.store(true, Ordering::SeqCst);
        Self
    }
}

impl HarnessAdapter for InitTrackingHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        Ok(request.run_without_context())
    }
}

/// Enable `fail_on_skipped` for one scenario and restore the ambient policy.
#[derive(Debug)]
struct FailOnSkippedEnabled;

impl FailOnSkippedEnabled {
    /// Enable the process-wide policy for the guard's lifetime.
    fn new() -> Self {
        rstest_bdd::config::set_fail_on_skipped(true);
        Self
    }
}

impl Drop for FailOnSkippedEnabled {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn fail_on_skipped_enabled() -> FailOnSkippedEnabled { FailOnSkippedEnabled::new() }

/// Model a credentials gate that is available only when requested.
fn credentials_gate(is_available: bool) -> Result<(), String> {
    if is_available {
        Ok(())
    } else {
        Err("credentials are not configured".to_owned())
    }
}

/// Precondition used by the skipping scenario.
fn credentials_absent() -> Result<(), String> { credentials_gate(false) }

/// Precondition used by the passing scenario.
fn credentials_present() -> Result<(), String> { credentials_gate(true) }

/// A step that panics if a skipped precondition lets execution reach it.
#[given("a step that must never run")]
fn step_that_must_never_run() {
    unreachable!("a skipped precondition must stop the scenario before any step runs");
}

/// A step with an observable side effect, proving the passing path executes.
#[given("a step that records execution")]
fn step_that_records_execution() { STEP_RAN.store(true, Ordering::SeqCst); }

/// An outline step that aborts if a rejected precondition lets it run.
#[given("an unreachable outline step for {row}")]
fn unreachable_outline_step(row: String) {
    unreachable!("the outline precondition must skip row {row}");
}

/// A fallible step that requests a skip through its return value.
#[given("a step returns a skip on demand")]
fn step_returns_skip_on_demand() -> StepResult<()> { skipped("permissions denied") }

/// The same request through the explicit `result` return hint.
#[given("a hinted step returns a skip", result)]
fn hinted_step_returns_a_skip() -> StepResult<()> { skipped("hinted step returned a skip") }

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "precondition skips the scenario",
    skip_unless = credentials_absent
)]
#[serial(skip_without_unwinding)]
fn precondition_skips(fail_on_skipped_enabled: FailOnSkippedEnabled) {
    let _ = &fail_on_skipped_enabled;
}

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "precondition passes",
    skip_unless = credentials_present
)]
#[serial(skip_without_unwinding)]
fn precondition_passes(fail_on_skipped_enabled: FailOnSkippedEnabled) {
    let _ = &fail_on_skipped_enabled;
}

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "a step returns a skip"
)]
#[serial(skip_without_unwinding)]
fn step_returns_skip(fail_on_skipped_enabled: FailOnSkippedEnabled) {
    let _ = &fail_on_skipped_enabled;
}

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "a hinted step returns a skip"
)]
#[serial(skip_without_unwinding)]
fn hinted_step_returns_skip(fail_on_skipped_enabled: FailOnSkippedEnabled) {
    let _ = &fail_on_skipped_enabled;
}

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "precondition skips the scenario",
    skip_unless = credentials_absent,
    harness = InitTrackingHarness
)]
#[serial(skip_without_unwinding)]
fn harness_precondition_skips() {}

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "precondition passes",
    skip_unless = credentials_present,
    harness = InitTrackingHarness
)]
#[serial(skip_without_unwinding)]
fn harness_precondition_passes() {}

#[scenario(
    path = "tests/features/skip_without_unwinding.feature",
    name = "an outline precondition skips every row",
    skip_unless = credentials_absent
)]
#[serial(skip_without_unwinding)]
fn outline_precondition_skips(row: String) {
    assert!(
        matches!(row.as_str(), "1" | "2"),
        "the outline row must be one of the Examples values",
    );
}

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

/// A failing precondition records a skip without entering a step.
#[test]
#[serial(skip_without_unwinding)]
fn precondition_skip_is_recorded_without_running_a_step() {
    let _ = drain_reports();
    precondition_skips();
    let record = only_record("precondition skip").expect("one record");
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "precondition skip: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some("credentials are not configured"),
        "the predicate's Display text must become the skip reason",
    );
    assert!(
        details.allow_skipped(),
        "the @allow_skipped tag must be honoured",
    );
    assert!(
        !details.forced_failure(),
        "an @allow_skipped scenario must not fail even with fail_on_skipped enabled",
    );
}

/// A precondition skip records every step as bypassed in diagnostics.
#[cfg(feature = "diagnostics")]
#[test]
#[serial(skip_without_unwinding)]
fn precondition_skip_records_every_step_as_bypassed() {
    let _ = drain_reports();
    precondition_skips();
    let dump = rstest_bdd::dump_registry().expect("the registry dump must serialize");
    let parsed: serde_json::Value =
        serde_json::from_str(&dump).expect("the registry dump must be valid JSON");
    let bypassed = parsed
        .get("bypassed_steps")
        .and_then(serde_json::Value::as_array)
        .expect("bypassed_steps must be an array");
    let entry = bypassed
        .iter()
        .find(|entry| {
            entry
                .get("scenario_name")
                .and_then(serde_json::Value::as_str)
                == Some("precondition skips the scenario")
                && entry
                    .get("feature_path")
                    .and_then(serde_json::Value::as_str)
                    == Some("tests/features/skip_without_unwinding.feature")
                && entry.get("pattern").and_then(serde_json::Value::as_str)
                    == Some("a step that must never run")
        })
        .expect("the precondition skip must record its step as bypassed");
    assert_eq!(
        entry.get("reason").and_then(serde_json::Value::as_str),
        Some("credentials are not configured"),
        "the bypass record must carry the predicate's Display text",
    );
}

/// A passing precondition proceeds and executes the scenario's steps.
#[test]
#[serial(skip_without_unwinding)]
fn passing_precondition_runs_the_step() {
    STEP_RAN.store(false, Ordering::SeqCst);
    let _ = drain_reports();
    precondition_passes();
    assert!(
        STEP_RAN.load(Ordering::SeqCst),
        "a passing precondition must let the step execute",
    );
    let record = only_record("passing precondition").expect("one record");
    assert!(
        matches!(record.status(), ScenarioStatus::Passed),
        "passing precondition: expected a pass, got {:?}",
        record.status(),
    );
}

/// A rejected precondition records the skip without initializing the harness.
#[test]
#[serial(skip_without_unwinding)]
fn precondition_skip_bypasses_harness_initialization() {
    HARNESS_CONSTRUCTED.store(false, Ordering::SeqCst);
    let _ = drain_reports();
    harness_precondition_skips();
    assert!(
        !HARNESS_CONSTRUCTED.load(Ordering::SeqCst),
        "a rejected precondition must not construct the harness adapter",
    );
    let record = only_record("harness precondition skip").expect("one record");
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "harness precondition skip: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some("credentials are not configured"),
        "the predicate's Display text must become the skip reason",
    );
}

/// A passing precondition constructs the harness and runs the scenario.
#[test]
#[serial(skip_without_unwinding)]
fn passing_precondition_initializes_harness() {
    HARNESS_CONSTRUCTED.store(false, Ordering::SeqCst);
    STEP_RAN.store(false, Ordering::SeqCst);
    let _ = drain_reports();
    harness_precondition_passes();
    assert!(
        HARNESS_CONSTRUCTED.load(Ordering::SeqCst),
        "a passing precondition must construct the harness adapter",
    );
    assert!(
        STEP_RAN.load(Ordering::SeqCst),
        "a passing precondition must let the harness run the step",
    );
    let record = only_record("harness passing precondition").expect("one record");
    assert!(
        matches!(record.status(), ScenarioStatus::Passed),
        "harness passing precondition: expected a pass, got {:?}",
        record.status(),
    );
}

/// An outline row records the precondition skip before any step.
#[test]
#[serial(skip_without_unwinding)]
fn outline_precondition_skip_is_recorded() {
    let _ = drain_reports();
    outline_precondition_skips(0, "1".to_owned());
    let record = only_record("outline precondition skip").expect("one record");
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "outline precondition skip: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some("credentials are not configured"),
        "the predicate's Display text must become the skip reason",
    );
}

/// A returned skip is recorded with its message and permits the scenario.
#[test]
#[serial(skip_without_unwinding)]
fn returned_skip_is_recorded_without_unwinding() {
    let _ = drain_reports();
    step_returns_skip();
    let record = only_record("returned skip").expect("one record");
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "returned skip: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some("permissions denied"),
        "the returned reason must survive into the report",
    );
    assert!(
        details.allow_skipped(),
        "the @allow_skipped tag must be honoured for a returned skip",
    );
}

/// The explicit `result` hint shares the returned-skip mapping.
#[test]
#[serial(skip_without_unwinding)]
fn hinted_returned_skip_is_recorded_without_unwinding() {
    let _ = drain_reports();
    hinted_step_returns_skip();
    let record = only_record("hinted returned skip").expect("one record");
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "hinted returned skip: expected a skipped status, got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some("hinted step returned a skip"),
        "the hinted step's reason must survive into the report",
    );
}

/// Proves the `make test-skip-abort` lane really compiled with `panic=abort`.
///
/// The test is ignored in unwinding builds so `make test` stays green. The
/// abort lane passes `--include-ignored`, so a silently dropped profile
/// override still runs this test and fails it instead of passing vacuously.
#[test]
#[cfg_attr(
    not(panic = "abort"),
    ignore = "the abort lane runs this test under --include-ignored"
)]
fn abort_profile_is_active() {
    // A local binding keeps `assert!` from tripping `assertions_on_constants`
    // while giving `manual_assert` a non-`if`-then form to accept.
    let profile_is_abort = cfg!(panic = "abort");
    assert!(
        profile_is_abort,
        "the abort lane must run this binary with panic=abort",
    );
}
