//! Integration-level conversion tests over real runner execution.
//!
//! The conversion's unit tests build outcomes by hand; this file drives the
//! production runner and converts the outcome it returns, so the whole path
//! from a source-neutral plan through execution to a reporting record is
//! exercised. The plan's source is deliberately not a `.feature` path: a
//! frontend is free to supply any document identity, and the runner and the
//! conversion must preserve it without a Gherkin dependency.
//!
//! This binary registers steps, so per D21 it lives in `tests/` rather than in
//! the crate's unit-test binary.

use rstest_bdd::{
    StepContext,
    StepKeyword,
    reporting::{ScenarioStatus as ReportStatus, conversion::record_from},
    runner::{
        FailureKind,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus as RunnerStatus,
        SourceLocation,
        precondition_skip,
        run_scenario,
    },
};
use rstest_bdd_macros::{given, then};

/// A step that resolves and passes.
#[given("a conversion integration step passes")]
fn conversion_step_passes() {}

/// A step that resolves, runs, and fails.
#[then("a conversion integration step fails")]
fn conversion_step_fails() {
    assert_eq!(
        1, 0,
        "deliberate failure from the conversion integration step"
    );
}

/// A step that resolves, runs, and requests a skip.
#[given("a conversion integration step skips")]
fn conversion_step_skips() {
    rstest_bdd::skip!("conversion integration wanted a skip");
}

/// A source-neutral plan with one passing step at a known line and column.
fn passing_plan() -> ScenarioPlan {
    ScenarioPlanBuilder::new("Source-neutral pass", "spec/cases.toml")
        .at_line(12)
        .tag("@spec")
        .step(step_invocation(
            StepKeyword::Given,
            "a conversion integration step passes",
            14,
        ))
        .build()
}

/// Build one invocation at `line` with column `column`.
fn step_invocation(
    keyword: StepKeyword,
    text: &'static str,
    line: u32,
) -> rstest_bdd::runner::StepInvocation {
    rstest_bdd::runner::StepInvocation::new(keyword, text).at(SourceLocation::new(
        "spec/cases.toml",
        line,
        Some(3),
    ))
}

/// A passing run from a non-Gherkin source converts with its identity intact.
#[test]
fn a_source_neutral_pass_keeps_its_identity() {
    let plan = passing_plan();
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
    assert_eq!(
        outcome.status(),
        RunnerStatus::Passed,
        "a passing step must produce a passed outcome; got {outcome:?}",
    );
    let record = record_from(&plan, &outcome).expect("a passing run converts");
    assert_eq!(record.scenario_name(), "Source-neutral pass");
    assert_eq!(record.feature_path(), "spec/cases.toml");
    assert_eq!(record.line(), Some(12));
    assert_eq!(record.tags(), &["@spec".to_owned()]);
    assert_eq!(record.status(), &ReportStatus::Passed);
}

/// A failing step converts to a failed record with its kind and terminal
/// coordinates taken from the plan's invocation.
#[test]
fn a_failing_run_converts_with_kind_and_terminal_coordinates() {
    let plan = ScenarioPlanBuilder::new("Source-neutral failure", "spec/cases.toml")
        .at_line(20)
        .step(step_invocation(
            StepKeyword::Then,
            "a conversion integration step fails",
            22,
        ))
        .build();
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
    assert_eq!(
        outcome.status(),
        RunnerStatus::Failed,
        "a failing step must produce a failed outcome; got {outcome:?}",
    );
    let record = record_from(&plan, &outcome).expect("a failed run converts");
    let ReportStatus::Failed(details) = record.status() else {
        panic!("expected a failed record; got {:?}", record.status());
    };
    assert_eq!(
        details.kind(),
        FailureKind::Panic,
        "an assert_eq! inside a step panics, so the failure must classify as a panic",
    );
    assert_eq!(details.scenario_path(), Some("spec/cases.toml"));
    assert_eq!(details.scenario_line(), Some(20));
    assert_eq!(details.terminal_path(), Some("spec/cases.toml"));
    assert_eq!(details.terminal_line(), Some(22));
    assert_eq!(details.terminal_column(), Some(3));
}

/// A step skip converts with its reason and terminal coordinates, and records
/// the plan's own skip permission rather than the ambient policy.
#[test]
fn a_step_skip_converts_with_reason_and_terminal() {
    let plan = ScenarioPlanBuilder::new("Source-neutral skip", "spec/cases.toml")
        .at_line(30)
        .allow_skipped(false)
        .tag("@spec")
        .step(step_invocation(
            StepKeyword::Given,
            "a conversion integration step skips",
            32,
        ))
        .build();
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
    assert_eq!(
        outcome.status(),
        RunnerStatus::Skipped,
        "a skip request must produce a skipped outcome; got {outcome:?}",
    );
    let record = record_from(&plan, &outcome).expect("a skip converts");
    let ReportStatus::Skipped(details) = record.status() else {
        panic!("expected a skipped record; got {:?}", record.status());
    };
    assert_eq!(
        details.message(),
        Some("conversion integration wanted a skip")
    );
    assert!(
        !details.allow_skipped(),
        "the plan did not permit skipping, so the record must not say it did",
    );
    assert!(
        !details.forced_failure(),
        "fail_on_skipped is off, so the skip is not forced",
    );
    assert_eq!(details.terminal_path(), Some("spec/cases.toml"));
    assert_eq!(details.terminal_line(), Some(32));
    assert_eq!(details.terminal_column(), Some(3));
}

/// A precondition skip issued through the public runner entry point has no
/// step coordinates, and its permission follows the plan's tag.
#[test]
fn a_precondition_skip_converts_without_terminal_coordinates() {
    let plan = ScenarioPlanBuilder::new("Source-neutral precondition", "spec/cases.toml")
        .at_line(40)
        .allow_skipped(true)
        .tag("@allow_skipped")
        .step(step_invocation(
            StepKeyword::Given,
            "a conversion integration step passes",
            42,
        ))
        .build();
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(true);
    let outcome = precondition_skip(&plan, scope, Some("gate closed".to_owned()));
    assert_eq!(
        outcome.status(),
        RunnerStatus::Skipped,
        "a precondition rejection must produce a skipped outcome; got {outcome:?}",
    );
    let skip = outcome.skip().expect("a skip record must be present");
    assert!(
        skip.is_precondition(),
        "the skip must be marked as a precondition rejection",
    );
    assert_eq!(skip.message(), Some("gate closed"));
    assert!(skip.allow_skipped(), "the plan permitted this skip");
    assert!(!skip.forced_failure(), "fail_on_skipped is off");
    assert!(skip.source().is_none(), "a precondition has no step source");

    let record = record_from(&plan, &outcome).expect("a precondition skip converts");
    let ReportStatus::Skipped(details) = record.status() else {
        panic!("expected a skipped record; got {:?}", record.status());
    };
    assert_eq!(details.message(), Some("gate closed"));
    assert_eq!(details.terminal_path(), None);
    assert_eq!(details.terminal_line(), None);
}

/// A forced precondition skip under `fail_on_skipped` folds to a failure and
/// converts with no terminal coordinates and `Other` kind.
#[test]
fn a_forced_precondition_skip_folds_and_converts() {
    let plan = ScenarioPlanBuilder::new("Forced precondition", "spec/cases.toml")
        .at_line(50)
        .allow_skipped(false)
        .step(step_invocation(
            StepKeyword::Given,
            "a conversion integration step passes",
            52,
        ))
        .build();
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(true);
    let outcome = precondition_skip(&plan, scope, Some("gate closed".to_owned()));
    assert_eq!(outcome.status(), RunnerStatus::Skipped);
    let fold = outcome.clone().into_harness_result();
    assert!(
        fold.is_err(),
        "a forced precondition skip must fold to a failure",
    );
    let record = record_from(&plan, &outcome).expect("a forced precondition skip converts");
    let ReportStatus::Skipped(details) = record.status() else {
        panic!("expected a skipped record; got {:?}", record.status());
    };
    assert_eq!(details.message(), Some("gate closed"));
    assert!(!details.allow_skipped());
    assert!(details.forced_failure());
    assert_eq!(details.terminal_path(), None);
}
