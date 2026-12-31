//! Unit tests for the runtime bridge macro-generated scenarios call.
//!
//! The bridge lowers compile-time scenario literals into a [`ScenarioPlan`],
//! runs it through the runner, publishes the converted record, and turns the
//! canonical fold failure into the pre-migration panic text. These tests pin
//! each of those contracts without the macro expansion itself.

use crate::{
    __macro_support::{macro_plan, publish_outcome},
    StepContext,
    StepKeyword,
    StepScope,
    reporting::{ScenarioStatus, drain, snapshot},
    runner::{ScenarioPlan, ScenarioPlanBuilder},
};

/// Drain records so a test starts and ends with an empty collector.
fn clear_reports() { let _ = drain(); }

/// Plan with one undefined step at line 6 under a scenario at line 5.
fn undefined_plan() -> ScenarioPlan {
    let tags = ["@smoke".to_owned()].into();
    macro_plan(
        "bridge demo",
        "tests/features/bridge.feature",
        5,
        StepScope::global(),
        &tags,
        false,
        &[(StepKeyword::Given, "an undefined bridge step", None, None)],
        &[Some(6)],
    )
}

#[test]
fn macro_plan_carries_identity_scope_and_step_lines() {
    let plan = undefined_plan();
    assert_eq!(
        plan.name(),
        "bridge demo",
        "the plan must keep the scenario name"
    );
    assert_eq!(
        plan.source(),
        "tests/features/bridge.feature",
        "the plan must keep the feature path",
    );
    assert_eq!(
        plan.source_line(),
        Some(5),
        "the plan must keep the scenario line"
    );
    assert_eq!(
        plan.scope(),
        StepScope::global(),
        "the plan must keep the scope"
    );
    assert_eq!(
        plan.tags().collect::<Vec<_>>(),
        ["@smoke"],
        "the plan must keep the tags"
    );
    let source = plan.steps()[0]
        .source()
        .expect("the step must carry its source");
    assert_eq!(source.line(), 6, "the step must carry its own line");
}

#[test]
fn zero_scenario_line_is_absent_rather_than_fabricated() {
    let tags = Vec::new().into();
    let plan = macro_plan(
        "no line",
        "tests/no_line.feature",
        0,
        StepScope::global(),
        &tags,
        false,
        &[(StepKeyword::Given, "a step", None, None)],
        &[None],
    );
    assert_eq!(
        plan.source_line(),
        None,
        "a zero line must lower to an absent line"
    );
    assert!(
        plan.steps()[0].source().is_none(),
        "an absent step line must leave the invocation without a source",
    );
}

#[test]
fn precondition_skip_publishes_the_effective_skip_record() {
    clear_reports();
    let plan = ScenarioPlanBuilder::new("skip demo", "tests/features/skip.feature")
        .at_line(3)
        .step_at(StepKeyword::Given, "an undefined skip step", 4)
        .build();
    let outcome = crate::runner::precondition_skip(
        &plan,
        crate::runner::ScenarioScope::new(&mut StepContext::default()).with_skip_policy(false),
        Some("gate closed".to_owned()),
    );
    let skip = outcome
        .skip()
        .expect("a precondition skip carries its skip record");
    assert_eq!(
        skip.message(),
        Some("gate closed"),
        "the reason must survive"
    );
    assert!(
        outcome.clone().into_harness_result().is_ok(),
        "a permitted precondition skip must fold cleanly",
    );
    publish_outcome(&plan, &outcome);
    let records = snapshot();
    assert_eq!(records.len(), 1, "the precondition must publish one record");
    let ScenarioStatus::Skipped(details) = records[0].status().clone() else {
        panic!(
            "the published record must be skipped, got {:?}",
            records[0].status()
        );
    };
    assert!(
        details.allow_skipped(),
        "an untagged skip with fail_on_skipped off records effective permission",
    );
    assert!(!details.forced_failure(), "the skip is permitted");
}
