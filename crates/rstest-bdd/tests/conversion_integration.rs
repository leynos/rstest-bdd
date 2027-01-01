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
    reporting::{
        FailedScenario,
        ScenarioRecord,
        ScenarioStatus as ReportStatus,
        SkippedScenario,
        conversion::record_from,
    },
    runner::{
        FailureKind,
        ScenarioOutcome,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus as RunnerStatus,
        SourceLocation,
        StepInvocation,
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

/// The scenario identity a converted record is expected to carry.
#[derive(Clone, Copy)]
struct ExpectedIdentity<'a> {
    /// The scenario's name.
    name: &'a str,
    /// The frontend document path.
    path: &'a str,
    /// The scenario's declared line, when known.
    line: Option<u32>,
    /// The scenario tags.
    tags: &'a [&'a str],
}

/// Run `plan` without a skip override and convert the outcome it produces.
fn run_and_convert(plan: &ScenarioPlan) -> (ScenarioOutcome, ScenarioRecord) {
    let mut ctx = StepContext::default();
    let outcome = run_scenario(plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
    let Ok(record) = record_from(plan, &outcome) else {
        panic!("a runner outcome must convert");
    };
    (outcome, record)
}

/// Assert the identity fields a converted record carries.
fn assert_identity(record: &ScenarioRecord, expected: ExpectedIdentity<'_>) {
    let ExpectedIdentity {
        name,
        path,
        line,
        tags,
    } = expected;
    assert_eq!(
        (record.scenario_name(), record.feature_path(), record.line()),
        (name, path, line),
        "the record must carry the plan's scenario identity",
    );
    assert_eq!(
        record.tags(),
        tags.iter().map(|tag| (*tag).to_owned()).collect::<Vec<_>>(),
        "the record must carry the plan's tags",
    );
}

/// Run a single-step plan at `scenario_line` and convert its outcome.
fn run_single(
    name: &'static str,
    scenario_line: u32,
    invocation: StepInvocation,
) -> (ScenarioOutcome, ScenarioRecord) {
    run_and_convert(&single_step_plan(name, scenario_line, invocation))
}

/// Assert the runner status the outcome carries.
fn assert_outcome_status(outcome: &ScenarioOutcome, expected: RunnerStatus) {
    assert_eq!(
        outcome.status(),
        expected,
        "the runner outcome status must match; got {outcome:?}",
    );
}

/// Borrow the failed details of a record, panicking on any other status.
fn expect_failed(record: &ScenarioRecord) -> &FailedScenario {
    match record.status() {
        ReportStatus::Failed(details) => details,
        other => panic!("expected a failed record; got {other:?}"),
    }
}

/// Borrow the skipped details of a record, panicking on any other status.
fn expect_skipped(record: &ScenarioRecord) -> &SkippedScenario {
    match record.status() {
        ReportStatus::Skipped(details) => details,
        other => panic!("expected a skipped record; got {other:?}"),
    }
}

/// Assert the terminal coordinates a report carries.
fn assert_terminal(
    terminal: (Option<&str>, Option<u32>, Option<u32>),
    expected: (Option<&str>, Option<u32>, Option<u32>),
    context: &str,
) {
    assert_eq!(
        terminal, expected,
        "terminal coordinates must come from the plan's invocation: {context}",
    );
}

/// Build a one-step plan at `scenario_line` over `invocation`, tagged `@spec`.
fn single_step_plan(
    name: &'static str,
    scenario_line: u32,
    invocation: StepInvocation,
) -> ScenarioPlan {
    ScenarioPlanBuilder::new(name, "spec/cases.toml")
        .at_line(scenario_line)
        .tag("@spec")
        .step(invocation)
        .build()
}

/// A passing run from a non-Gherkin source converts with its identity intact.
#[test]
fn a_source_neutral_pass_keeps_its_identity() {
    let plan = passing_plan();
    let (outcome, record) = run_and_convert(&plan);
    assert_outcome_status(&outcome, RunnerStatus::Passed);
    assert_identity(
        &record,
        ExpectedIdentity {
            name: "Source-neutral pass",
            path: "spec/cases.toml",
            line: Some(12),
            tags: &["@spec"],
        },
    );
    assert_eq!(record.status(), &ReportStatus::Passed);
}

/// A failing step converts to a failed record with its kind and terminal
/// coordinates taken from the plan's invocation.
#[test]
fn a_failing_run_converts_with_kind_and_terminal_coordinates() {
    let (outcome, record) = run_single(
        "Source-neutral failure",
        20,
        step_invocation(StepKeyword::Then, "a conversion integration step fails", 22),
    );
    assert_outcome_status(&outcome, RunnerStatus::Failed);
    let details = expect_failed(&record);
    assert_eq!(
        (
            details.kind(),
            details.scenario_path(),
            details.scenario_line(),
        ),
        (FailureKind::Panic, Some("spec/cases.toml"), Some(20)),
        "a panic from a step must classify as a panic and keep the scenario identity",
    );
    assert_terminal(
        (
            details.terminal_path(),
            details.terminal_line(),
            details.terminal_column(),
        ),
        (Some("spec/cases.toml"), Some(22), Some(3)),
        "failing step",
    );
}

/// A step skip converts with its reason and terminal coordinates, and records
/// the plan's own skip permission rather than the ambient policy.
#[test]
fn a_step_skip_converts_with_reason_and_terminal() {
    let (outcome, record) = run_single(
        "Source-neutral skip",
        30,
        step_invocation(
            StepKeyword::Given,
            "a conversion integration step skips",
            32,
        ),
    );
    assert_outcome_status(&outcome, RunnerStatus::Skipped);
    let details = expect_skipped(&record);
    assert_eq!(
        (
            details.message(),
            details.allow_skipped(),
            details.forced_failure(),
        ),
        (Some("conversion integration wanted a skip"), false, false),
        "the skip reason must survive and the record must carry the plan's permission",
    );
    assert_terminal(
        (
            details.terminal_path(),
            details.terminal_line(),
            details.terminal_column(),
        ),
        (Some("spec/cases.toml"), Some(32), Some(3)),
        "skipping step",
    );
}

/// An empty plan rejected by its precondition fails as an empty plan, not as
/// a permitted skip.
///
/// This pins the agreement between the runner's assembly, the fold and the
/// conversion: before the empty-plan rule gained precedence over terminals,
/// the outcome was `Skipped` while the fold reported `EmptyPlan` and the
/// record reported an ordinary skip with zero `JUnit` failures.
#[test]
fn an_empty_precondition_plan_fails_as_an_empty_plan() {
    let plan = ScenarioPlanBuilder::new("Empty precondition", "spec/cases.toml")
        .at_line(40)
        .allow_skipped(true)
        .build();
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(true);
    let outcome = precondition_skip(&plan, scope, Some("gate closed".to_owned()));
    assert_outcome_status(&outcome, RunnerStatus::Failed);
    assert!(
        outcome.clone().into_harness_result().is_err(),
        "an empty plan must never fold to a clean pass",
    );

    let record = record_from(&plan, &outcome).expect("an empty plan failure converts");
    let details = expect_failed(&record);
    assert_eq!(
        (
            details.kind(),
            details.terminal_path(),
            details.scenario_path(),
        ),
        (FailureKind::EmptyPlan, None, Some("spec/cases.toml")),
        "an empty plan failure keeps the scenario document and no terminal",
    );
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
    assert_outcome_status(&outcome, RunnerStatus::Skipped);
    let skip = outcome.skip().expect("a skip record must be present");
    assert_eq!(
        (
            skip.is_precondition(),
            skip.message(),
            skip.allow_skipped(),
            skip.forced_failure(),
            skip.source().is_some(),
        ),
        (true, Some("gate closed"), true, false, false),
        "a precondition skip carries the gate's message and no step source",
    );

    let record = record_from(&plan, &outcome).expect("a precondition skip converts");
    let details = expect_skipped(&record);
    assert_terminal(
        (
            details.terminal_path(),
            details.terminal_line(),
            details.terminal_column(),
        ),
        (None, None, None),
        "precondition skip",
    );
    assert_eq!(details.message(), Some("gate closed"));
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
    assert!(
        outcome.clone().into_harness_result().is_err(),
        "a forced precondition skip must fold to a failure",
    );
    let record = record_from(&plan, &outcome).expect("a forced precondition skip converts");
    let details = expect_skipped(&record);
    assert_eq!(
        (
            details.message(),
            details.allow_skipped(),
            details.forced_failure(),
            details.terminal_path(),
            details.terminal_line(),
        ),
        (Some("gate closed"), false, true, None, None),
        "a forced precondition skip records its message, forced flag and no terminal",
    );
}
