//! Unit tests for the generated-scenario plan builder and step bridge.
//!
//! The macro emits a declarative [`MacroPlanSpec`] and routes every step result
//! through [`MacroStepBridge`]; these tests drive both seams directly, without
//! the macro, to pin what the generated code relies on: the five-tuple step
//! row's optional source line reaching the plan, the `scenario_line == 0`
//! no-line rule, the one terminal event stopping later steps as bypassed, and
//! out-of-range indices being ignored without inventing a record.

use std::{cell::Cell, sync::Arc};

use serial_test::serial;

use crate::{
    ExecutionError,
    StepError,
    StepKeyword,
    context::step_bridge::{MacroPlanSpec, MacroStepBridge, macro_plan},
    reporting::ScenarioTags,
    runner::{
        FailureKind,
        ScenarioOutcome,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioStatus,
        SourceLocation,
        StepStatus,
        ValueFate,
    },
};

/// A handler error that classifies as [`FailureKind::Assertion`].
fn handler_failed() -> ExecutionError {
    ExecutionError::HandlerFailed {
        index: 0,
        keyword: StepKeyword::Given,
        text: "a step".to_owned(),
        error: Arc::new(StepError::ExecutionError {
            pattern: "a step".to_owned(),
            function: "a_step".to_owned(),
            message: "boom".to_owned(),
        }),
        feature_path: "notes/generated.md".to_owned(),
        scenario_name: "generated".to_owned(),
    }
}

/// Build a two-step plan whose steps are written at lines 10 and 12.
fn two_step_plan() -> ScenarioPlan {
    ScenarioPlanBuilder::new("generated", "notes/generated.md")
        .at_line(8)
        .step_at(StepKeyword::Given, "a passing step", 10)
        .step_at(StepKeyword::Then, "a trailing step", 12)
        .build()
}

/// The outcome of a bridge driven through the supplied step results.
fn outcome_of(plan: &ScenarioPlan, record: impl FnOnce(&mut MacroStepBridge)) -> ScenarioOutcome {
    let mut bridge = MacroStepBridge::new(plan.clone(), false);
    record(&mut bridge);
    bridge.into_outcome()
}

/// The plan metadata a `MacroPlanSpec` declares, asserted field by field.
fn assert_plan_metadata(plan: &ScenarioPlan) {
    assert_eq!(plan.name(), "generated", "the spec names the scenario");
    assert_eq!(
        plan.source(),
        "notes/generated.md",
        "the spec supplies the document path"
    );
    assert_eq!(
        plan.source_line(),
        Some(8),
        "a positive scenario line is recorded on the plan"
    );
    assert_eq!(
        plan.tags().collect::<Vec<_>>(),
        ["@fast", "@generated"],
        "the spec's tags keep their order"
    );
    assert!(plan.allow_skipped(), "the plan keeps its skip permission");
    assert_eq!(
        plan.scope(),
        crate::StepScope::global(),
        "the spec supplies the step-library scope"
    );
}

/// The source coordinates each plan step carries, checked as parallel rows.
fn assert_step_source_rows(plan: &ScenarioPlan) {
    let lines: Vec<Option<u32>> = plan
        .steps()
        .iter()
        .map(|step| step.source().map(SourceLocation::line))
        .collect();
    assert_eq!(
        lines,
        [Some(10), None, Some(12)],
        "each step row's optional line reaches its invocation, and an absent line stays absent"
    );
    let paths: Vec<Option<&str>> = plan
        .steps()
        .iter()
        .map(|step| step.source().map(SourceLocation::path))
        .collect();
    assert!(
        paths
            .iter()
            .all(|path| *path == Some("notes/generated.md") || path.is_none()),
        "every located step takes the plan's document path: {paths:?}"
    );
    let columns: Vec<Option<u32>> = plan
        .steps()
        .iter()
        .map(|step| step.source().and_then(SourceLocation::column))
        .collect();
    assert_eq!(
        columns,
        [None, None, None],
        "the generated step rows carry no column"
    );
}

#[test]
fn macro_plan_carries_step_source_lines_and_scenario_metadata() {
    let tags: ScenarioTags = vec!["@fast".to_owned(), "@generated".to_owned()].into();
    let steps = [
        (StepKeyword::Given, "a passing step", None, None, Some(10)),
        (StepKeyword::When, "a step without a line", None, None, None),
        (StepKeyword::Then, "a trailing step", None, None, Some(12)),
    ];
    let plan = macro_plan(MacroPlanSpec {
        scenario_name: "generated",
        feature_path: "notes/generated.md",
        scenario_line: 8,
        scope: crate::StepScope::global(),
        tags: &tags,
        allow_skipped: true,
        steps: &steps,
    });

    assert_plan_metadata(&plan);
    assert_step_source_rows(&plan);
}

#[test]
fn macro_plan_with_a_zero_scenario_line_reports_no_line() {
    let tags: ScenarioTags = Vec::new().into();
    let steps = [(StepKeyword::Given, "a passing step", None, None, Some(10))];
    let plan = macro_plan(MacroPlanSpec {
        scenario_name: "generated",
        feature_path: "notes/generated.md",
        scenario_line: 0,
        scope: crate::StepScope::global(),
        tags: &tags,
        allow_skipped: false,
        steps: &steps,
    });

    assert_eq!(
        plan.source_line(),
        None,
        "a zero scenario line means the frontend supplied none"
    );
    assert!(
        plan.tags().next().is_none(),
        "an empty tag list yields no tags"
    );
    assert!(
        plan.steps()
            .first()
            .is_some_and(|step| step.source().map(SourceLocation::line) == Some(10)),
        "the step's own line is still recorded when the scenario line is absent"
    );
}

#[test]
fn record_step_keeps_the_failing_steps_terminal_source() {
    let plan = two_step_plan();
    let outcome = outcome_of(&plan, |bridge| {
        bridge.record_step(0, Err(handler_failed()), |_| ValueFate::NoMatch);
    });

    assert_eq!(
        outcome.status(),
        ScenarioStatus::Failed,
        "a failing step makes the outcome fail"
    );
    let first = outcome
        .steps()
        .first()
        .expect("the failing step is recorded");
    assert_eq!(
        first.status(),
        StepStatus::Failed,
        "the failing step is recorded as failed"
    );
    assert_eq!(
        first.failure_kind(),
        Some(FailureKind::Assertion),
        "the step's ExecutionError classifies as an assertion failure"
    );
    assert_eq!(
        first.source().map(SourceLocation::line),
        Some(10),
        "the failing step keeps the plan row's source line"
    );
    assert_eq!(
        outcome
            .terminal_source()
            .map(|source| (source.path(), source.line())),
        Some(("notes/generated.md", 10)),
        "the outcome's terminal source is the failing invocation's location"
    );
    let failure = outcome
        .failure()
        .expect("a failed outcome carries a failure record");
    assert_eq!(
        failure.step_source().map(SourceLocation::line),
        Some(10),
        "the failure record carries the same terminal line"
    );
}

#[test]
fn record_step_marks_later_steps_bypassed_without_running_them() {
    let plan = two_step_plan();
    let inserted = Cell::new(false);
    let mut bridge = MacroStepBridge::new(plan.clone(), false);
    bridge.record_step(0, Err(handler_failed()), |_| ValueFate::NoMatch);
    assert!(
        bridge.has_step_failure(),
        "a failed step records a terminal failure event"
    );
    bridge.record_step(1, Ok(Some(Box::new(7_u32))), |_value| {
        inserted.set(true);
        ValueFate::Inserted
    });
    assert!(
        !inserted.get(),
        "a step after the terminal failure must not reach insertion, so its body never ran"
    );
    let outcome = bridge.into_outcome();

    assert_eq!(
        outcome.steps().len(),
        2,
        "the outcome carries one record per planned invocation"
    );
    let trailing = outcome
        .steps()
        .get(1)
        .expect("the trailing invocation is recorded");
    assert_eq!(
        trailing.status(),
        StepStatus::Bypassed,
        "the step after the failure is bypassed"
    );
    assert_eq!(
        trailing.source().map(SourceLocation::line),
        Some(12),
        "the bypassed record still names its planned source line"
    );
}

#[test]
fn mark_skipped_records_the_skip_and_bypasses_later_steps() {
    let plan = two_step_plan();
    let mut bridge = MacroStepBridge::new(plan.clone(), false);
    bridge.record_step(
        0,
        Err(ExecutionError::Skip {
            message: Some("deferred to the skip handler".to_owned()),
        }),
        |_| ValueFate::NoMatch,
    );
    assert!(
        !bridge.is_terminal(),
        "a skip signal is left for mark_skipped to record as terminal"
    );
    bridge.mark_skipped(0, Some("waiting on upstream".to_owned()));
    assert!(
        bridge.is_terminal(),
        "mark_skipped records the terminal event"
    );
    bridge.record_step(1, Ok(None), |_| ValueFate::NoMatch);
    let outcome = bridge.into_outcome();

    assert_eq!(
        outcome.status(),
        ScenarioStatus::Skipped,
        "a marked skip makes the outcome skip"
    );
    let skip = outcome
        .skip()
        .expect("a skipped outcome carries a skip record");
    assert_eq!(skip.at(), 0, "the skip is attributed to its own index");
    assert_eq!(
        skip.message(),
        Some("waiting on upstream"),
        "the skip carries the handler's message"
    );
    assert_eq!(
        outcome.steps().len(),
        2,
        "the skipped step and the bypassed tail are both recorded"
    );
    let first = outcome
        .steps()
        .first()
        .expect("the skipped invocation is recorded");
    assert_eq!(
        first.status(),
        StepStatus::Skipped,
        "the signal's step is recorded as skipped, not passed"
    );
    let trailing = outcome
        .steps()
        .get(1)
        .expect("the trailing invocation is recorded");
    assert_eq!(
        trailing.status(),
        StepStatus::Bypassed,
        "the step after the skip is bypassed"
    );
}

#[test]
fn record_step_ignores_an_out_of_range_index() {
    let plan = two_step_plan();
    let mut bridge = MacroStepBridge::new(plan.clone(), false);
    bridge.record_step(9, Err(handler_failed()), |_| ValueFate::NoMatch);
    assert!(
        !bridge.is_terminal(),
        "an unknown index must not record a terminal event"
    );
    bridge.record_step(0, Ok(None), |_| ValueFate::NoMatch);
    bridge.record_step(1, Ok(None), |_| ValueFate::NoMatch);
    let outcome = bridge.into_outcome();

    assert_eq!(
        outcome.status(),
        ScenarioStatus::Passed,
        "the known steps all passed, with nothing recorded for the unknown index"
    );
    assert_eq!(
        outcome.steps().len(),
        2,
        "an out-of-range index pushes no detail record"
    );
    assert!(
        outcome
            .steps()
            .iter()
            .all(|step| step.status() == StepStatus::Passed),
        "both planned invocations are recorded as passed"
    );
}

#[test]
#[serial]
fn bridge_keeps_the_policy_resolved_before_a_global_change() {
    crate::config::set_fail_on_skipped(false);
    let plan = two_step_plan();
    let mut bridge = MacroStepBridge::new(plan.clone(), crate::config::fail_on_skipped());
    crate::config::set_fail_on_skipped(true);
    let skip = ExecutionError::Skip {
        message: Some("waiting on upstream".to_owned()),
    };
    bridge.record_step(0, Err(skip), |_| ValueFate::NoMatch);
    bridge.mark_skipped(0, Some("waiting on upstream".to_owned()));
    let outcome = bridge.into_outcome();
    crate::config::clear_fail_on_skipped_override();

    let skip_record = outcome.skip().expect("a marked skip carries a record");
    assert!(
        !skip_record.forced_failure(),
        "a bridge handed the run-start policy must not re-read the changed global",
    );
    assert!(
        skip_record.allow_skipped(),
        "fail_on_skipped false at run start permits the skip even after the global flips",
    );
}
