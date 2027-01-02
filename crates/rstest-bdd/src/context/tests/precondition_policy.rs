//! Policy-resolution tests for the precondition publication bridge.
//!
//! `finish_precondition` takes the run-start `fail_on_skipped` value as an
//! explicit argument rather than resolving it from process-global state. These
//! tests hold the global at the opposite value to prove the argument is the
//! only policy source.

use serial_test::serial;

use crate::{
    StepKeyword,
    context::outcome_publisher::finish_precondition,
    reporting::{self, drain},
    runner::{ScenarioPlan, ScenarioPlanBuilder},
};

/// Restore the process-global `fail_on_skipped` override on drop.
struct GlobalOverrideGuard;

impl Drop for GlobalOverrideGuard {
    fn drop(&mut self) { crate::config::clear_fail_on_skipped_override(); }
}

/// A one-step precondition plan at lines 40/42.
fn precondition_plan() -> ScenarioPlan {
    ScenarioPlanBuilder::new("Precondition policy", "spec/cases.toml")
        .at_line(40)
        .step_at(StepKeyword::Given, "a step", 42)
        .build()
}

/// `finish_precondition` takes its policy only from its explicit argument:
/// with `fail_on_skipped` `false`, a global `true` set at call time must not
/// force the skip.
#[test]
#[serial]
fn finish_precondition_reads_only_its_explicit_policy_false() {
    let _guard = GlobalOverrideGuard;
    crate::config::set_fail_on_skipped(true);
    let _ = drain();
    finish_precondition(&precondition_plan(), false, Some("gate closed".to_owned()));
    let records = drain();
    assert_eq!(records.len(), 1, "the bridge publishes exactly one record");
    let Some(record) = records.first() else {
        panic!("the published record must exist");
    };
    let reporting::ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "a permitted skip must publish a skip, got {:?}",
            record.status()
        );
    };
    assert!(
        !details.forced_failure(),
        "an explicit false must win over a global true at call time"
    );
}

/// With `fail_on_skipped` `true`, a global `false` must not permit the skip:
/// the explicit argument forces the skip and panics after publishing.
#[test]
#[serial]
fn finish_precondition_reads_only_its_explicit_policy_true() {
    let _guard = GlobalOverrideGuard;
    crate::config::set_fail_on_skipped(false);
    let _ = drain();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        finish_precondition(&precondition_plan(), true, Some("gate closed".to_owned()));
    }));
    assert!(
        result.is_err(),
        "an explicit true must force the skip even while the global is false"
    );
    let records = drain();
    assert_eq!(records.len(), 1, "the bridge publishes exactly one record");
    let Some(record) = records.first() else {
        panic!("the published record must exist");
    };
    let reporting::ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "a forced skip must publish a skip, got {:?}",
            record.status()
        );
    };
    assert!(
        details.forced_failure(),
        "an explicit true must record the forced-failure consequence"
    );
}
