//! Property tests for the `skip_unless` precondition route.
//!
//! The generated test must run no step when the predicate returns `Err`,
//! record every step as bypassed with the predicate's `Display` text, and run
//! every step in order when it returns `Ok`. The generator varies the
//! predicate outcome and reason text; the three-step scenario fixes the shape
//! the macro can generate.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use proptest::{
    prelude::*,
    test_runner::{TestCaseError, TestCaseResult, TestRunner},
};
use rstest_bdd::reporting::{ScenarioStatus, drain as drain_reports};
use rstest_bdd_macros::{given, scenario};
use rstest_bdd_patterns::MutexExt;
use serial_test::serial;

/// Number of steps in the generated scenario.
const STEP_COUNT: usize = 3;

/// Counts step executions across property cases.
static EXECUTED: AtomicUsize = AtomicUsize::new(0);

/// Whether the dynamic predicate accepts the scenario.
static GATE_AVAILABLE: AtomicBool = AtomicBool::new(false);

/// Reason returned by the dynamic predicate when it rejects the scenario.
static GATE_REASON: Mutex<Option<String>> = Mutex::new(None);

/// Predicate whose outcome is controlled by the current property case.
fn dynamic_gate() -> Result<(), String> {
    if GATE_AVAILABLE.load(Ordering::SeqCst) {
        return Ok(());
    }
    let reason = GATE_REASON
        .lock_ignoring_poison()
        .clone()
        .unwrap_or_default();
    Err(reason)
}

/// Shared body for the three distinct scenario steps.
fn record_precondition_step() { EXECUTED.fetch_add(1, Ordering::SeqCst); }

#[given("a recorded precondition step alpha")]
fn recorded_alpha() { record_precondition_step(); }

#[given("a recorded precondition step beta")]
fn recorded_beta() { record_precondition_step(); }

#[given("a recorded precondition step gamma")]
fn recorded_gamma() { record_precondition_step(); }

#[scenario(
    path = "tests/features/skip_precondition_props.feature",
    name = "three recorded steps",
    skip_unless = dynamic_gate
)]
#[serial(skip_precondition_props)]
fn three_step_precondition_scenario() {}

/// Run the generated scenario and assert the outcome for one property case.
fn assert_case(available: bool, reason: &str) -> TestCaseResult {
    GATE_AVAILABLE.store(available, Ordering::SeqCst);
    *GATE_REASON.lock_ignoring_poison() = Some(reason.to_owned());
    EXECUTED.store(0, Ordering::SeqCst);
    let _ = drain_reports();

    three_step_precondition_scenario();

    let records = drain_reports();
    let [record] = records.as_slice() else {
        return Err(TestCaseError::fail(format!(
            "expected exactly one scenario record, got {}",
            records.len()
        )));
    };
    if available {
        prop_assert_eq!(
            EXECUTED.load(Ordering::SeqCst),
            STEP_COUNT,
            "a passing precondition must run every step",
        );
        prop_assert!(
            matches!(record.status(), ScenarioStatus::Passed),
            "a passing precondition must record a pass, got {:?}",
            record.status(),
        );
        return Ok(());
    }
    prop_assert_eq!(
        EXECUTED.load(Ordering::SeqCst),
        0,
        "a rejected precondition must run no step",
    );
    let ScenarioStatus::Skipped(details) = record.status() else {
        return Err(TestCaseError::fail(format!(
            "a rejected precondition must record a skip, got {:?}",
            record.status()
        )));
    };
    prop_assert_eq!(
        details.message(),
        Some(reason),
        "the predicate's Display text must become the skip reason",
    );
    assert_bypassed_steps(reason)?;
    Ok(())
}

/// Assert every step is recorded as bypassed with the current reason.
#[cfg(feature = "diagnostics")]
fn assert_bypassed_steps(reason: &str) -> TestCaseResult {
    let dump = rstest_bdd::dump_registry()
        .map_err(|error| TestCaseError::fail(format!("registry dump failed: {error}")))?;
    let parsed: serde_json::Value = serde_json::from_str(&dump)
        .map_err(|error| TestCaseError::fail(format!("registry dump was not JSON: {error}")))?;
    let bypassed = parsed
        .get("bypassed_steps")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| TestCaseError::fail("bypassed_steps must be an array"))?;
    let count = bypassed
        .iter()
        .filter(|entry| {
            entry
                .get("scenario_name")
                .and_then(serde_json::Value::as_str)
                == Some("three recorded steps")
                && entry.get("reason").and_then(serde_json::Value::as_str) == Some(reason)
        })
        .count();
    prop_assert_eq!(
        count,
        STEP_COUNT,
        "a precondition skip must record every step as bypassed",
    );
    Ok(())
}

/// Without diagnostics the bypassed records are not exposed.
#[cfg(not(feature = "diagnostics"))]
fn assert_bypassed_steps(_reason: &str) -> TestCaseResult { Ok(()) }

/// Any predicate outcome and reason text must satisfy the route's contract.
#[test]
#[serial(skip_precondition_props)]
fn precondition_skip_property() {
    let strategy = (any::<bool>(), "[a-z][a-z0-9 _-]{0,24}");
    let mut runner = TestRunner::default();
    runner
        .run(&strategy, |(available, reason)| {
            assert_case(available, &reason)
        })
        .expect("the precondition skip property must hold");
}
