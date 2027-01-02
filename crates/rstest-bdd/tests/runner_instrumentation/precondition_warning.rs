//! The precondition terminal warning carries the scenario's own identity.
//!
//! A rejected `skip_unless` precondition never enters a driver, so the
//! `scenario` span the drivers open is not current when the terminal warning is
//! emitted. Without identity fields on the warning itself, a permitted
//! precondition skip — which panics nothing — leaves no log-stream signal
//! saying which scenario stopped. The warning therefore carries the plan's
//! `name`, `source` and `line`, plus whether a reason was supplied, and never
//! the rejection text.
//!
//! Split from the parent file because the subject is the precondition entry
//! point's instrumentation, and the parent already holds the four D14 events the
//! drivers emit. The parent's capture helpers are reused, so no second
//! subscriber is defined here.

use rstest_bdd::{
    StepContext,
    StepKeyword,
    runner::{ScenarioPlan, ScenarioPlanBuilder, ScenarioScope, ScenarioStatus, precondition_skip},
};
use tracing::Level;

use super::capture::{Captured, capture, seen, value};

/// The rejection text supplied by the caller in the message-present case.
///
/// A distinctive literal so the absence assertion cannot collide with the
/// warning's own fixed text.
const REJECTION: &str = "precondition gate closed for instrumentation";

/// A plan with a scenario line and one step line, so both coordinates render.
fn precondition_plan() -> ScenarioPlan {
    ScenarioPlanBuilder::new("Preconditioned", "notes/preconditioned.md")
        .at_line(42)
        .step_at(StepKeyword::Given, "an instrumented step passes", 43)
        .build()
}

/// The single `WARN` capture whose `has_message` field marks the precondition
/// terminal warning.
#[track_caller]
fn precondition_warning(captured: &[Captured]) -> &Captured {
    let mut warnings = captured
        .iter()
        .filter(|item| item.level == Level::WARN)
        .filter(|item| item.carries("has_message"));
    let Some(first) = warnings.next() else {
        panic!("the precondition terminal must warn once; captured {captured:?}");
    };
    assert!(
        warnings.next().is_none(),
        "the precondition terminal must warn exactly once; captured {captured:?}",
    );
    first
}

/// The rejection warning names the plan and flags the supplied reason.
#[test]
fn the_precondition_warning_carries_the_plan_identity_and_message_presence() {
    let (captured, _guard) = capture(Level::WARN);
    let mut ctx = StepContext::default();
    let plan = precondition_plan();

    let outcome = precondition_skip(
        &plan,
        ScenarioScope::new(&mut ctx).with_skip_policy(false),
        Some(REJECTION.to_owned()),
    );
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Skipped,
        "a permitted precondition rejection must produce a skip",
    );

    let all = seen(&captured);
    let warning = precondition_warning(&all);
    assert_eq!(value(&warning.values, "name"), "Preconditioned");
    assert_eq!(value(&warning.values, "source"), "notes/preconditioned.md");
    // `tracing` records an `Option<u32>` through its inner value, so the
    // scenario line renders as the number alone (see `capture.rs`).
    assert_eq!(value(&warning.values, "line"), "42");
    assert_eq!(value(&warning.values, "has_message"), "true");
    for (field, rendered) in &warning.values {
        assert!(
            !rendered.contains(REJECTION),
            "the rejection text must never reach the log; field `{field}` carried `{rendered}`, and the full capture was {:?}",
            warning.values,
        );
    }
}

/// A rejection with no reason still warns and reports its absence.
#[test]
fn the_precondition_warning_reports_an_absent_reason() {
    let (captured, _guard) = capture(Level::WARN);
    let mut ctx = StepContext::default();
    let plan = precondition_plan();

    let outcome = precondition_skip(
        &plan,
        ScenarioScope::new(&mut ctx).with_skip_policy(false),
        None,
    );
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Skipped,
        "a permitted precondition rejection must produce a skip",
    );

    let all = seen(&captured);
    let warning = precondition_warning(&all);
    assert_eq!(value(&warning.values, "name"), "Preconditioned");
    assert_eq!(value(&warning.values, "source"), "notes/preconditioned.md");
    assert_eq!(value(&warning.values, "line"), "42");
    assert_eq!(value(&warning.values, "has_message"), "false");
}
