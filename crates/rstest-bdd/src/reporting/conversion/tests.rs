//! Unit tests for the D5 conversion.
//!
//! Every case here is non-vacuous in the same way: the conversion could return
//! the wrong record, or the wrong error, and each test names which. An error the
//! engine's own assembly cannot produce is built by hand, so
//! the test observes the branch firing rather than assuming it does.

mod failure;
mod policy;
mod support;

use super::{ConversionError, record_from};
use crate::{
    StepKeyword,
    execution::ExecutionError,
    reporting::ScenarioStatus,
    runner::{
        ScenarioFailure,
        ScenarioIdentity,
        ScenarioOutcome,
        ScenarioOutcomeParts,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioSkip,
        ScenarioStatus as RunnerStatus,
        SkipPolicyRecord,
        SkipRecord,
        StepOutcome,
        ValueFate,
        test_invocation,
    },
};

/// A two-step plan with a line, a tag, and a source path.
///
/// Infallible: the builder takes owned literals and cannot fail, so this needs
/// no `#[test]`-only escape hatch.
fn plan() -> ScenarioPlan {
    ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
        .at_line(42)
        .tag("@allow_skipped")
        .step_at(StepKeyword::Given, "a calculator", 43)
        .step_at(StepKeyword::Then, "the result is 4", 45)
        .build()
}

/// The first step, passed and returning nothing.
fn first_step() -> StepOutcome {
    StepOutcome::passed(
        0,
        &test_invocation(StepKeyword::Given, "a calculator", None),
        None,
    )
}

/// A step-not-found error naming the second invocation.
fn not_found() -> ExecutionError {
    ExecutionError::StepNotFound {
        index: 1,
        keyword: StepKeyword::Then,
        text: "the result is 4".into(),
        feature_path: "notes/arithmetic.md".into(),
        scenario_name: "Add two numbers".into(),
    }
}

/// A plan and a passing outcome convert into a record carrying both.
///
/// This is the smoke test D5 asks for: the claim that the two models are
/// reconcilable at all. It fails if any of the four plan-side fields stops
/// reaching the record, which is the loss the conversion exists to prevent — a
/// record that dropped its scenario name still records, and nothing downstream
/// would notice.
#[test]
fn a_passing_run_converts() {
    let plan = plan();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![
            first_step(),
            StepOutcome::passed(
                1,
                &test_invocation(StepKeyword::Then, "the result is 4", None),
                None,
            ),
        ],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    assert_eq!(
        outcome.scenario_path(),
        plan.source(),
        "the outcome and the plan must agree on the document; the plan stays canonical",
    );
    assert_eq!(
        outcome.scenario_line(),
        plan.source_line(),
        "and on the scenario's declared line",
    );
    let record = record_from(&plan, &outcome).expect("a passing run has a representation");

    assert_eq!(record.scenario_name(), "Add two numbers");
    assert_eq!(record.feature_path(), "notes/arithmetic.md");
    assert_eq!(
        record.line(),
        Some(42),
        "the plan's line must reach the record"
    );
    assert_eq!(
        record.tags(),
        &["@allow_skipped".to_owned()],
        "the plan's tags must reach the record; the outcome does not carry them",
    );
    assert_eq!(
        record.status(),
        &ScenarioStatus::Passed,
        "a passing run must record as passed",
    );
}

/// A skipped run converts, and its resolved skip policy survives the crossing.
///
/// The three `reporting::SkippedScenario` fields are asserted together because they are
/// one decision: the runner resolves `allow_skipped` and `forced_failure` once,
/// and a conversion that recomputed either from the other would be free to
/// disagree with the outcome it was handed.
#[test]
fn a_skipped_run_converts_with_its_policy() {
    let plan = plan();
    let skip = ScenarioSkip::new(
        1,
        SkipRecord {
            message: Some("pending".into()),
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: true,
        },
    );
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Skipped,
        steps: vec![
            first_step(),
            StepOutcome::skipped(
                1,
                &test_invocation(StepKeyword::Then, "the result is 4", None),
                Some("pending".into()),
            ),
        ],
        skip: Some(skip),
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("a skipped run has a representation");

    let ScenarioStatus::Skipped(stored) = record.status() else {
        panic!(
            "a skipped run must record as skipped; got {:?}",
            record.status()
        );
    };
    assert_eq!(stored.message(), Some("pending"));
    assert!(
        !stored.allow_skipped(),
        "the scenario did not permit skipping, and the record must not say it did",
    );
    assert!(
        stored.forced_failure(),
        "policy forced this skip to fail, and the record must carry that",
    );
}

/// A zero-step pass reports [`ConversionError::EmptyPlan`], not a passing record.
///
/// The canonical false green, one layer up from where
/// `into_harness_result` already refuses it: a frontend whose parser produced
/// nothing from a document must not be recorded as a scenario that passed. The
/// conversion reads `status()` rather than calling the fold, so nothing else in
/// this path would catch it.
///
/// The non-vacuity control is [`a_passing_run_converts`]: it differs from this
/// case in exactly one field — the step list — so a conversion that refused
/// every run, or that keyed off the status alone, would fail one of the two.
#[test]
fn an_empty_pass_reports_the_gap() {
    let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md").build();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: Vec::new(),
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    assert_eq!(
        record_from(&plan, &outcome),
        Err(ConversionError::EmptyPlan),
        "a plan that parsed to no steps has no passing record to build",
    );
}

/// A skipped run is still converted when its step list is empty.
///
/// The negative control for the guard above in its other direction: the empty
/// check is scoped to the `Passed` arm, so it must not swallow a skip that
/// happens to carry no per-step records — a real shape, since a skip can be
/// requested before any invocation is recorded. A guard written over
/// `outcome.steps().is_empty()` without the status would report this run as an
/// empty plan and lose its skip policy.
#[test]
fn a_stepless_skip_still_converts() {
    let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md").build();
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: Some("pending".into()),
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: true,
        },
    );
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Skipped,
        steps: Vec::new(),
        skip: Some(skip),
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("a stepless skip still has a record");
    let ScenarioStatus::Skipped(stored) = record.status() else {
        panic!(
            "the status must survive the crossing; got {:?}",
            record.status()
        );
    };
    assert!(
        stored.forced_failure(),
        "and the guard above must not have intercepted it on the way",
    );
}

/// A failed run converts to a failed record, carrying its kind and identity.
///
/// A failed outcome no longer has to be refused: `reporting::ScenarioStatus`
/// now has a `Failed` variant, so the converted record says `Failed` rather
/// than degrading to a pass.
#[test]
fn a_failed_run_converts_to_a_failed_record() {
    let plan = plan();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Failed,
        steps: vec![
            first_step(),
            StepOutcome::failed(
                1,
                &test_invocation(StepKeyword::Then, "the result is 4", None),
                not_found(),
            ),
        ],
        skip: None,
        failure: Some(ScenarioFailure::step(
            ScenarioIdentity::of(&plan),
            1,
            not_found(),
            None,
        )),
        scenario: ScenarioIdentity::of(&plan),
    });

    let record =
        record_from(&plan, &outcome).expect("a failed run now has a reporting representation");
    let ScenarioStatus::Failed(details) = record.status() else {
        panic!(
            "a failed run must record as failed; got {:?}",
            record.status()
        );
    };
    assert_eq!(
        details.kind(),
        crate::runner::FailureKind::Undefined,
        "the failure classification must survive the crossing",
    );
    assert_eq!(
        details.scenario_path(),
        Some("notes/arithmetic.md"),
        "the scenario identity must survive the crossing",
    );
}

/// A plan with no line converts with the line absent rather than inventing one.
///
/// `ScenarioMetadata::line` is a non-optional `u32`, so a frontend that does
/// not track scenario lines — which D3 permits, since the source identity is
/// opaque — has no record at all. Substituting `0` would write a coordinate the
/// frontend never observed into a reportable artefact; `SourceLocation` already
/// rejects zero as a line for exactly that reason.
#[test]
fn a_plan_without_a_line_reports_the_gap() {
    let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
        .step_at(StepKeyword::Given, "a calculator", 43)
        .build();
    assert_eq!(
        plan.source_line(),
        None,
        "the builder must not invent a line"
    );
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![first_step()],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome)
        .expect("a plan without a line still converts, with the line absent");
    assert_eq!(
        record.line(),
        None,
        "an absent scenario line must stay absent rather than be invented",
    );
}

/// A skipped status with no skip record reports the gap rather than panicking.
///
/// The engine cannot build this state: `assemble` produces `Skipped` and the
/// skip record from one match arm. So it is constructed by hand here, and that
/// is the point — a branch whose firing has never been observed is
/// indistinguishable from no branch at all, and this one's entire justification
/// is that it is reachable in principle.
#[test]
fn a_skip_without_a_record_reports_the_gap() {
    let plan = plan();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Skipped,
        steps: vec![
            StepOutcome::skipped(
                0,
                &test_invocation(StepKeyword::Given, "a calculator", None),
                None,
            ),
            StepOutcome::bypassed(
                1,
                &test_invocation(StepKeyword::Then, "the result is 4", None),
            ),
        ],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    assert!(matches!(
        record_from(&plan, &outcome),
        Err(ConversionError::InconsistentSkip { .. })
    ));
}

/// A passed step's value fate does not reach the record, deliberately.
///
/// `reporting` has no vocabulary for [`ValueFate`], and nothing downstream
/// branches on it: the runtime already warns for `AmbiguousIgnored` at
/// insertion time, and `NoMatch` is a runner-side diagnostic about a value
/// reaching no later step. Recorded as a test rather than as prose so a future
/// reader sees the omission was considered; if 13.2.1 does need it, it will
/// find the requirement here rather than at migration time.
#[test]
fn a_value_fate_does_not_reach_the_record() {
    let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
        .step_at(StepKeyword::Given, "a calculator", 43)
        .build();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: vec![StepOutcome::passed(
            0,
            &test_invocation(StepKeyword::Given, "a calculator", None),
            Some(ValueFate::AmbiguousIgnored),
        )],
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });

    let record = record_from(&plan, &outcome).expect("a passing run has a representation");
    assert_eq!(
        record.status(),
        &ScenarioStatus::Passed,
        "an ambiguous insertion is not a scenario failure, so the run still records as passed",
    );
}
