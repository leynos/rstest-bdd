//! Unit tests for the runtime bridge macro-generated scenarios call.
//!
//! The bridge lowers compile-time scenario literals into a [`ScenarioPlan`],
//! runs it through the runner, publishes the converted record, and turns the
//! canonical fold failure into the pre-migration panic text. These tests pin
//! each of those contracts without the macro expansion itself.

use serial_test::serial;

use crate::{
    __macro_support::{MacroPlanSpec, macro_plan, publish_outcome},
    StepContext,
    StepKeyword,
    StepScope,
    reporting::{ScenarioStatus, drain, snapshot},
    runner::{ScenarioPlan, ScenarioPlanBuilder},
};

/// Drain records so a test starts and ends with an empty collector.
fn clear_reports() { let _ = drain(); }

/// The varying parts of a one-step bridge plan.
#[derive(Clone, Copy)]
struct OneStepPlan<'a> {
    scenario_name: &'static str,
    feature_path: &'static str,
    scenario_line: u32,
    tags: &'a [&'a str],
    step_text: &'a str,
    step_line: u32,
}

/// Lower a one-step plan through `macro_plan`, the generated-code seam.
fn one_step_plan(spec: OneStepPlan<'_>) -> ScenarioPlan {
    let tags: crate::reporting::ScenarioTags = spec
        .tags
        .iter()
        .map(|tag| (*tag).to_owned())
        .collect::<Vec<_>>()
        .into();
    macro_plan(MacroPlanSpec {
        scenario_name: spec.scenario_name,
        feature_path: spec.feature_path,
        scenario_line: spec.scenario_line,
        scope: StepScope::global(),
        tags: &tags,
        allow_skipped: false,
        steps: &[(
            StepKeyword::Given,
            spec.step_text,
            None,
            None,
            Some(spec.step_line),
        )],
    })
}

#[test]
fn macro_plan_carries_identity_scope_and_step_lines() {
    let plan = one_step_plan(OneStepPlan {
        scenario_name: "bridge demo",
        feature_path: "tests/features/bridge.feature",
        scenario_line: 5,
        tags: &["@smoke"],
        step_text: "an undefined bridge step",
        step_line: 6,
    });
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
    let first = plan.steps().first().expect("the plan must carry its step");
    let source = first.source().expect("the step must carry its source");
    assert_eq!(source.line(), 6, "the step must carry its own line");
}

#[test]
fn zero_scenario_line_is_absent_rather_than_fabricated() {
    let tags = Vec::new().into();
    let plan = macro_plan(MacroPlanSpec {
        scenario_name: "no line",
        feature_path: "tests/no_line.feature",
        scenario_line: 0,
        scope: StepScope::global(),
        tags: &tags,
        allow_skipped: false,
        steps: &[(StepKeyword::Given, "a step", None, None, None)],
    });
    assert_eq!(
        plan.source_line(),
        None,
        "a zero line must lower to an absent line"
    );
    let first = plan.steps().first().expect("the plan must carry its step");
    assert!(
        first.source().is_none(),
        "an absent step line must leave the invocation without a source",
    );
}

#[test]
#[serial]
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
    let Some(record) = records.first() else {
        panic!("the precondition must publish a record");
    };
    let ScenarioStatus::Skipped(details) = record.status().clone() else {
        panic!(
            "the published record must be skipped, got {:?}",
            record.status()
        );
    };
    assert!(
        !details.allow_skipped(),
        "the record carries the plan's own permission, not the effective one",
    );
    assert!(!details.forced_failure(), "the skip is permitted");
}

/// A plan with one step, enough for pass assembly, named for test isolation.
///
/// The report collector is process-global, so each recorder test names its
/// scenario distinctly and drains only its own records.
fn pass_plan(name: &'static str) -> ScenarioPlan {
    one_step_plan(OneStepPlan {
        scenario_name: name,
        feature_path: "tests/features/pass.feature",
        scenario_line: 3,
        tags: &[],
        step_text: "a passing bridge step",
        step_line: 4,
    })
}

/// Drain the collector and return records naming `demo`.
fn records_for(demo: &str) -> Vec<crate::reporting::ScenarioRecord> {
    drain()
        .into_iter()
        .filter(|record| record.scenario_name() == demo)
        .collect()
}

#[test]
#[serial]
fn pass_recorder_publishes_a_pass_on_drop() {
    clear_reports();
    {
        let _recorder = crate::__macro_support::PassRecorder::new(pass_plan("pass on drop"), false);
    }
    let records = records_for("pass on drop");
    assert_eq!(
        records.len(),
        1,
        "dropping the recorder publishes one record"
    );
    let Some(record) = records.first() else {
        panic!("dropping the recorder must publish a record");
    };
    assert!(
        matches!(record.status(), ScenarioStatus::Passed),
        "an unrecorded drop publishes a pass, got {:?}",
        record.status(),
    );
}

#[test]
#[serial]
fn pass_recorder_suppressed_by_mark_recorded() {
    clear_reports();
    {
        let recorder =
            crate::__macro_support::PassRecorder::new(pass_plan("marked recorder"), false);
        recorder.mark_recorded();
    }
    assert!(
        records_for("marked recorder").is_empty(),
        "a marked recorder must publish nothing on drop",
    );
}

#[test]
#[serial]
fn pass_recorder_waits_for_completion_when_required() {
    clear_reports();
    {
        let _recorder = crate::__macro_support::PassRecorder::new(pass_plan("harness body"), true);
    }
    assert!(
        records_for("harness body").is_empty(),
        "a harness body dropped before completion must not record a pass",
    );
    {
        let recorder = crate::__macro_support::PassRecorder::new(pass_plan("harness body"), true);
        let () = recorder.complete(());
    }
    assert_eq!(
        records_for("harness body").len(),
        1,
        "completing the harness body publishes the pass",
    );
}

#[test]
#[serial]
#[should_panic(expected = "scenario failed: the plan contained no steps")]
fn pass_recorder_rejects_an_empty_plan() {
    clear_reports();
    let plan = ScenarioPlanBuilder::new("empty demo", "tests/features/empty.feature")
        .at_line(3)
        .build();
    let _recorder = crate::__macro_support::PassRecorder::new(plan, false);
}

#[test]
#[serial]
fn an_empty_plan_records_as_a_failure_not_a_pass() {
    clear_reports();
    let plan = ScenarioPlanBuilder::new("empty record", "tests/features/empty.feature")
        .at_line(3)
        .build();
    let outcome = crate::runner::assemble(
        Vec::new(),
        None,
        crate::runner::SkipPolicy::for_plan(&plan),
        crate::runner::scenario_identity(&plan),
    );
    publish_outcome(&plan, &outcome);
    let records = records_for("empty record");
    assert_eq!(records.len(), 1, "an empty plan publishes one record");
    let Some(record) = records.first() else {
        panic!("an empty plan must publish a record");
    };
    assert!(
        matches!(record.status(), ScenarioStatus::Failed(_)),
        "an empty plan must never record as a pass, got {:?}",
        record.status(),
    );
}

/// The bridge borrows the winner's scope instead of dropping it: after
/// `run_plan_sync` returns, the scope's step-returned override is still alive
/// until the caller drops the scope.
#[test]
#[serial]
fn run_plan_sync_leaves_scope_cleanup_to_the_caller() {
    use std::cell::Cell;

    use crate::{InsertOutcome, runner::ScenarioScope};

    #[derive(Debug)]
    struct BridgeProbe;

    thread_local! {
        static DROPS: Cell<usize> = const { Cell::new(0) };
    }

    impl Drop for BridgeProbe {
        fn drop(&mut self) { DROPS.with(|count| count.set(count.get() + 1)); }
    }

    static FIXTURE: BridgeProbe = BridgeProbe;

    clear_reports();
    let plan = ScenarioPlanBuilder::new("scope owner", "tests/features/scope.feature")
        .at_line(3)
        .step_at(StepKeyword::Given, "an undefined scope step", 4)
        .build();
    let mut ctx = StepContext::default();
    ctx.insert("bridge_probe", &FIXTURE);
    let inserted = ctx.insert_value(Box::new(BridgeProbe));
    assert!(
        matches!(inserted, InsertOutcome::Inserted(None)),
        "the override must be recorded against the unique BridgeProbe fixture",
    );
    let reporting = crate::__macro_support::FailureReporting {
        rule_name: None,
        example_pairs: None,
        step_sources: &[("Given", "an undefined scope step")],
    };
    let mut scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::__macro_support::run_plan_sync(&plan, &mut scope, &reporting);
    }));
    assert!(panic.is_err(), "the undefined step must panic the bridge");
    assert_eq!(
        DROPS.with(Cell::get),
        0,
        "the bridge must not drop the scope, so the override is still alive",
    );
    drop(scope);
    assert_eq!(
        DROPS.with(Cell::get),
        1,
        "dropping the caller-owned scope runs cleanup and drops the override once",
    );
    drop(ctx);
    assert_eq!(
        DROPS.with(Cell::get),
        1,
        "the context drop must not drop the override again",
    );
}
