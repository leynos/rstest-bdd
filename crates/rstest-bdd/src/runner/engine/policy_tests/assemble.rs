//! LEM-2, INV-13: the terminal record and the fold.
//!
//! `assemble` stores what the driver observed and derives nothing the fold can
//! derive. A skip in particular stores **no** failure — forced or not — because
//! [`ScenarioOutcome::into_harness_result`](crate::runner::ScenarioOutcome::into_harness_result)
//! decides that, and two sources of truth for it would eventually disagree.

use super::fixtures::*;
use crate::{
    StepKeyword,
    runner::{
        FailureSite,
        ScenarioStatus,
        engine::policy::{Terminal, assemble},
        outcome::{StepOutcome, StepStatus},
        source::SourceLocation,
        test_invocation,
    },
};

// --- assemble: the terminal shapes --------------------------------------

/// A permitted skip stores the skip record and **no** failure.
///
/// This is the shape D16 could not express. The forced-skip failure is
/// derived at fold time, so storing one here as well would be a second source
/// of truth; the fold decides, and `is_passed` deliberately does not.
#[test]
fn a_permitted_skip_stores_no_failure() {
    let outcome = assemble(
        vec![skipped(0), bypassed(1)],
        Some(skip_terminal(Some("waiting on upstream"))),
        PERMITTED,
        identity(),
    );

    assert_eq!(outcome.status(), ScenarioStatus::Skipped);
    assert!(outcome.failure().is_none(), "a skip is not a failure");
    let record = outcome.skip().expect("a skip record is stored");
    assert_eq!(record.at(), 0);
    assert_eq!(record.message(), Some("waiting on upstream"));
    assert!(record.allow_skipped(), "the plan permitted this skip");
    assert!(!record.forced_failure());
    assert_eq!(outcome.into_harness_result(), Ok(()));
}

/// A refused skip also stores no failure — the fold derives it.
#[test]
fn a_refused_skip_stores_no_failure_but_folds_to_one() {
    let outcome = assemble(
        vec![skipped(0)],
        Some(skip_terminal(None)),
        REFUSED,
        identity(),
    );

    assert_eq!(outcome.status(), ScenarioStatus::Skipped);
    assert!(
        outcome.failure().is_none(),
        "the failure is derived by the fold, never stored",
    );
    let record = outcome.skip().expect("a skip record is stored");
    assert!(record.forced_failure());
    assert!(!record.allow_skipped(), "the effective flag is recorded");

    let Err(failure) = outcome.into_harness_result() else {
        panic!("a refused skip must fail the suite");
    };
    assert_eq!(
        failure.site(),
        FailureSite::ForcedSkip(0),
        "a refused skip is sited at the skipping step",
    );
    assert_eq!(
        failure.skip().map(crate::runner::ScenarioSkip::at),
        Some(0),
        "the forced skip carries the whole skip record",
    );
}

/// The recorded `allow_skipped` is the *effective* one, so D10's invariant
/// `forced_failure == !allow_skipped && fail_on_skipped` holds of the record.
///
/// Without the `|| !fail_on_skipped` term a plan-level `allow_skipped = false`
/// with a permissive scope would record `allow_skipped: false` and
/// `forced_failure: false`, breaking the identity the policy rows assert.
#[test]
fn a_permissive_scope_records_an_effective_allow_skipped() {
    let outcome = assemble(
        vec![skipped(0)],
        Some(skip_terminal(None)),
        PERMISSIVE,
        identity(),
    );

    let record = outcome.skip().expect("a skip record is stored");
    assert!(
        record.allow_skipped(),
        "the effective flag folds in fail_on_skipped = false",
    );
    assert!(!record.forced_failure());
    assert_eq!(outcome.into_harness_result(), Ok(()));
}

/// A skip's source comes from the `Terminal`, not from `details` by index.
///
/// That is what makes `status: Skipped` and `skip: Some(_)` inseparable: one
/// match arm produces both, so no index can be out of range.
#[test]
fn the_skip_records_the_terminal_source() {
    let outcome = assemble(
        vec![skipped(0)],
        Some(skip_terminal(None)),
        PERMITTED,
        identity(),
    );

    let record = outcome.skip().expect("a skip record is stored");
    assert_eq!(
        record.source().map(SourceLocation::line),
        Some(12),
        "the skipping step's line is recorded",
    );
}

#[test]
fn a_failure_stores_the_step_failure() {
    let error = not_found();
    let outcome = assemble(
        vec![failed(0), bypassed(1)],
        Some(Terminal::Fail {
            index: 0,
            error: error.clone(),
            source: Some(location()),
        }),
        PERMITTED,
        identity(),
    );

    assert_eq!(outcome.status(), ScenarioStatus::Failed);
    assert!(outcome.skip().is_none());
    let Some(failure) = outcome.failure() else {
        panic!(
            "a failed run stores a step failure, got {:?}",
            outcome.failure()
        );
    };
    assert_eq!(
        failure.site(),
        FailureSite::Step(0),
        "the failure is sited at the failing step",
    );
    assert_eq!(
        failure.error(),
        Some(&error),
        "the error is carried verbatim"
    );
    assert_eq!(
        failure
            .step_source()
            .map(crate::runner::SourceLocation::line),
        Some(12),
        "and the terminal invocation's location is carried with it",
    );
}

/// A full pass has neither a skip nor a failure.
#[test]
fn a_complete_run_has_no_terminal_event() {
    let outcome = assemble(vec![passed(0), passed(1)], None, PERMITTED, identity());

    assert_eq!(outcome.status(), ScenarioStatus::Passed);
    assert!(outcome.skip().is_none());
    assert!(outcome.failure().is_none());
    assert_eq!(outcome.into_harness_result(), Ok(()));
}

/// Every planned invocation is recorded, and everything after the terminal is
/// `Bypassed`. INV-2's structural half, checkable here without a registry.
#[test]
fn assemble_preserves_the_record_it_was_handed() {
    let outcome = assemble(
        vec![skipped(0), bypassed(1), bypassed(2)],
        Some(skip_terminal(None)),
        PERMITTED,
        identity(),
    );

    assert_eq!(outcome.steps().len(), 3);
    assert_eq!(
        outcome.steps().first().map(StepOutcome::status),
        Some(StepStatus::Skipped)
    );
    let statuses = outcome
        .steps()
        .iter()
        .map(StepOutcome::status)
        .collect::<Vec<_>>();
    assert_eq!(
        statuses,
        vec![
            StepStatus::Skipped,
            StepStatus::Bypassed,
            StepStatus::Bypassed
        ],
    );
}

/// The empty plan is INV-13's case, and assembly is where it is decided.
///
/// `assemble` reports [`ScenarioStatus::Failed`] carrying an `EmptyPlan`
/// failure because a scenario that ran no steps proves nothing; the fold keeps
/// its own defensive check for hand-built outcomes. Pinning both here stops
/// the status and the fold from disagreeing about whether the plan passed.
#[test]
fn an_empty_plan_is_a_failure_that_also_folds_to_a_failure() {
    let outcome = assemble(Vec::new(), None, PERMITTED, identity());

    assert_eq!(outcome.status(), ScenarioStatus::Failed);
    let Some(failure) = outcome.failure() else {
        panic!("an empty plan must carry an empty-plan failure: {outcome:?}");
    };
    assert_eq!(
        failure.site(),
        FailureSite::EmptyPlan,
        "an empty plan fails at the empty-plan site",
    );
    assert!(
        failure.step_source().is_none(),
        "an empty-plan failure has no step source",
    );
    let Err(folded) = outcome.into_harness_result() else {
        panic!("an empty plan must not fold to a clean pass");
    };
    assert_eq!(
        folded.site(),
        FailureSite::EmptyPlan,
        "the fold rejects the empty plan at the same site",
    );
}

/// An empty plan is an empty-plan failure even when a precondition rejected
/// it.
///
/// The empty-plan precedence matches the fold and the conversion: without it,
/// an empty plan rejected by its precondition assembled as `Skipped` while
/// `into_harness_result` reported `EmptyPlan`, so a report could disagree with
/// the outcome it was converted from.
#[test]
fn an_empty_plan_rejected_by_its_precondition_is_still_an_empty_plan() {
    let outcome = assemble(
        Vec::new(),
        Some(Terminal::PreconditionSkip {
            message: Some("gate closed".into()),
        }),
        PERMITTED,
        identity(),
    );

    assert_eq!(
        outcome.status(),
        ScenarioStatus::Failed,
        "the empty-plan rule must take precedence over the precondition skip",
    );
    assert!(
        outcome.skip().is_none(),
        "a failed empty plan must not also carry a skip record",
    );
    let Some(failure) = outcome.failure() else {
        panic!("an empty plan must carry an empty-plan failure: {outcome:?}");
    };
    assert_eq!(
        failure.site(),
        FailureSite::EmptyPlan,
        "the failure is sited at the empty plan, not the precondition",
    );
    let Err(folded) = outcome.into_harness_result() else {
        panic!("an empty plan must not fold to a clean pass");
    };
    assert_eq!(
        folded.site(),
        FailureSite::EmptyPlan,
        "the fold reports the same site the outcome carries",
    );
}

/// A driver that captured the wrong terminal trips the debug assertion.
///
/// `assemble` is only ever handed records whose first terminal matches the
/// terminal the driver captured; the proof in `verus/scenario_fold` shows the
/// drivers build that shape. The debug assertion is the development-time
/// sentinel for that invariant, so a mismatch must panic under
/// `debug_assertions` rather than assemble a contradictory outcome.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the recorded statuses must have the first terminal the driver captured")]
fn a_mismatched_terminal_trips_the_debug_assertion() {
    let _outcome = assemble(
        vec![passed(0), passed(1)],
        Some(Terminal::Fail {
            index: 1,
            error: not_found(),
            source: Some(location()),
        }),
        PERMITTED,
        identity(),
    );
}

/// The insertion fate reaches the outcome untouched.
///
/// `assemble` does not recompute it — the driver recorded what `insert_value`
/// returned. A value that matched no fixture must still be visible as
/// `NoMatch`, because that is the only signal for the case the runtime
/// otherwise leaves silent (INV-12).
#[test]
fn a_recorded_insertion_fate_is_preserved() {
    let fate = crate::runner::ValueFate::NoMatch;
    let step = StepOutcome::passed(
        0,
        &test_invocation(StepKeyword::Given, "a calculator", Some(&location())),
        Some(fate),
    );
    let outcome = assemble(vec![step], None, PERMITTED, identity());

    assert_eq!(
        outcome
            .steps()
            .first()
            .and_then(StepOutcome::value_insertion),
        Some(fate)
    );
}
