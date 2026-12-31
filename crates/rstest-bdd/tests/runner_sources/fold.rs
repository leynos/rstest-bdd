//! Folded and unfolded source identity (S3-S9, SRC-3, SRC-4, SRC-9).
//!
//! The parent's table asserts what a run records. This file asserts what a
//! caller reads after the canonical fold: the failing or skipping invocation's
//! own location, the scenario's document, and — for a forced skip — the skip
//! record itself. Every row also asserts the unfolded outcome's failure, so a
//! fold that dropped a value is distinguishable from an outcome that never had
//! one.

use googletest::prelude::{assert_that, eq};
use rstest::rstest;
use rstest_bdd::{
    StepContext,
    StepKeyword,
    runner::{
        FailureKind,
        FailureSite,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus,
        SourceLocation,
        StepInvocation,
        StepOutcome,
        StepStatus,
        run_scenario,
    },
};

use super::{
    cases::{Case, Runner, Shape, Terminal},
    steps,
};

/// Assert a value names the case's document and scenario line.
///
/// One helper for the outcome and the folded failure, so the two assertions
/// cannot drift and the module has no duplicated bodies.
fn assert_identity(path: &str, line: Option<u32>, case: Case, subject: &str) {
    assert_eq!(
        path,
        case.terminal.source().path(),
        "{subject} names the plan's document ({case:?})",
    );
    assert_eq!(
        line,
        Some(41),
        "{subject} carries the scenario line the plan recorded ({case:?})",
    );
}

/// A folded step failure keeps its location (S3, S5, S8, SRC-4).
#[rstest]
fn a_folded_step_failure_keeps_the_supplied_location(
    #[values(
        Terminal::Undefined,
        Terminal::Ambiguous,
        Terminal::MissingFixture,
        Terminal::Assertion,
        Terminal::Panic
    )]
    terminal: Terminal,
    #[values(Shape::LineAndColumn, Shape::LineOnly, Shape::Absent)] shape: Shape,
) {
    let case = Case::new(terminal, Runner::Sync, shape);
    let outcome = case.run();
    let expected = case.expected_location(1);

    assert_identity(
        outcome.scenario_path(),
        outcome.scenario_line(),
        case,
        "the outcome",
    );

    let Some(failure) = outcome.failure() else {
        panic!("a failing terminal stores a failure ({case:?})");
    };
    assert_eq!(
        failure.step_source(),
        expected.as_ref(),
        "the unfolded failure carries the failing step's location ({case:?})",
    );
    assert_identity(
        failure.scenario_path(),
        failure.scenario_line(),
        case,
        "the folded failure",
    );

    let Err(folded) = outcome.into_harness_result() else {
        panic!("a failed run must fold to a failure ({case:?})");
    };
    assert_eq!(
        folded.site(),
        FailureSite::Step(1),
        "the fold must site the failure at the failing step ({case:?})",
    );
    assert_eq!(
        folded.step_source(),
        expected.as_ref(),
        "the folded failure keeps the failing step's location ({case:?})",
    );
    let Some(kind) = terminal.expected_kind() else {
        panic!("a failing terminal names a classification ({case:?})");
    };
    assert_that!(folded.error().map(FailureKind::of), eq(Some(kind)));
    assert_identity(
        folded.scenario_path(),
        folded.scenario_line(),
        case,
        "the folded failure",
    );
}

/// A folded forced skip keeps its location and its skip record (S6, SRC-4).
#[rstest]
fn a_folded_forced_skip_keeps_its_location_and_skip(
    #[values(Shape::LineAndColumn, Shape::LineOnly, Shape::Absent)] shape: Shape,
) {
    let case = Case::new(Terminal::ForcedSkip, Runner::Sync, shape);
    let outcome = case.run();
    let expected = case.expected_location(1);

    assert_that!(outcome.status(), eq(ScenarioStatus::Skipped));
    assert_identity(
        outcome.scenario_path(),
        outcome.scenario_line(),
        case,
        "the outcome",
    );
    assert_eq!(
        outcome.terminal_source(),
        expected.as_ref(),
        "the unfolded outcome reports the skipping step's location ({case:?})",
    );

    let Err(folded) = outcome.into_harness_result() else {
        panic!("a forced skip must fold to a failure ({case:?})");
    };
    assert_eq!(
        folded.site(),
        FailureSite::ForcedSkip(1),
        "the fold must site the failure at the skipping step ({case:?})",
    );
    assert_eq!(
        folded.step_source(),
        expected.as_ref(),
        "the folded failure keeps the skipping step's location ({case:?})",
    );
    let Some(skip) = folded.skip() else {
        panic!("a forced-skip failure carries the skip record ({case:?})");
    };
    assert_eq!(
        skip.at(),
        1,
        "the folded skip must name the skipping step ({case:?})",
    );
    assert_eq!(
        skip.source(),
        expected.as_ref(),
        "the folded skip must keep the skipping step's location ({case:?})",
    );
    assert_identity(
        folded.scenario_path(),
        folded.scenario_line(),
        case,
        "the folded failure",
    );
}

/// A permitted skip folds to `Ok` while its outcome still reports the location.
#[rstest]
fn a_permitted_skip_folds_to_ok_with_its_location(
    #[values(Shape::LineAndColumn, Shape::LineOnly, Shape::Absent)] shape: Shape,
) {
    let case = Case::new(Terminal::PermittedSkip, Runner::Sync, shape);
    let outcome = case.run();
    let expected = case.expected_location(1);

    assert_identity(
        outcome.scenario_path(),
        outcome.scenario_line(),
        case,
        "the outcome",
    );
    assert_eq!(
        outcome.terminal_source(),
        expected.as_ref(),
        "the outcome must report the skipping step's location ({case:?})",
    );
    assert_eq!(
        outcome.into_harness_result(),
        Ok(()),
        "a permitted skip must fold to a clean pass ({case:?})",
    );
}

/// A folded empty plan names its document and has no step location (S7).
#[rstest]
#[case::with_line("spec/cases.toml", Some(30))]
#[case::without_line("notes/empty.md", None)]
fn a_folded_empty_plan_names_its_document(
    #[case] path: &'static str,
    #[case] scenario_line: Option<u32>,
) {
    let mut builder = ScenarioPlanBuilder::new("empty", path);
    if let Some(line) = scenario_line {
        builder = builder.at_line(line);
    }
    let plan = builder.build();
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));

    assert_that!(outcome.status(), eq(ScenarioStatus::Failed));
    assert_eq!(
        outcome
            .failure()
            .map(rstest_bdd::runner::ScenarioFailure::site),
        Some(rstest_bdd::runner::FailureSite::EmptyPlan),
        "an empty plan is a structured empty-plan failure",
    );
    assert_eq!(
        outcome.scenario_path(),
        path,
        "the outcome must name the plan's document",
    );
    assert_eq!(
        outcome.scenario_line(),
        scenario_line,
        "the outcome must keep the plan's scenario line",
    );

    let Err(folded) = outcome.into_harness_result() else {
        panic!("an empty plan must fold to a failure");
    };
    assert_eq!(
        folded.site(),
        FailureSite::EmptyPlan,
        "the fold must site the failure at the empty plan",
    );
    assert_eq!(folded.step_source(), None, "no invocation exists to locate");
    assert_eq!(
        folded.scenario_path(),
        path,
        "the fold must keep the scenario's document",
    );
    assert_eq!(
        folded.scenario_line(),
        scenario_line,
        "the fold must keep the scenario line",
    );
}

/// Every status reports the scenario identity (S8).
#[rstest]
fn every_status_reports_the_scenario_identity(
    #[values(
        Terminal::None,
        Terminal::PermittedSkip,
        Terminal::ForcedSkip,
        Terminal::Undefined,
        Terminal::Ambiguous,
        Terminal::MissingFixture,
        Terminal::Assertion,
        Terminal::Panic
    )]
    terminal: Terminal,
) {
    let case = Case::new(terminal, Runner::Sync, Shape::LineAndColumn);
    let outcome = case.run();
    assert_identity(
        outcome.scenario_path(),
        outcome.scenario_line(),
        case,
        "the outcome",
    );
}

/// The step index joins a frontend's own side table (SRC-9, D11).
///
/// A frontend with a richer source map — byte ranges, for instance — keys it by
/// the failure's step index rather than forcing that map into a
/// `SourceLocation`. The assertion is that the index the failure reports
/// selects the failing invocation's row in a test-owned table built from the
/// plan's own coordinates.
#[rstest]
fn the_step_index_joins_a_frontend_side_table(
    #[values(Terminal::Undefined, Terminal::Assertion)] terminal: Terminal,
) {
    let case = Case::new(terminal, Runner::Sync, Shape::LineAndColumn);
    let table: Vec<(u32, Option<u32>)> = (0..3)
        .map(|index| {
            let location = case
                .expected_location(index)
                .expect("the table's rows are all located");
            (location.line(), location.column())
        })
        .collect();
    let outcome = case.run();
    let Err(folded) = outcome.clone().into_harness_result() else {
        panic!("a failing terminal must fold to a failure ({case:?})");
    };
    let FailureSite::Step(index) = folded.site() else {
        panic!("a step failure is sited at its step ({case:?})");
    };
    let Some(source) = folded.step_source() else {
        panic!("the failure carries its step location ({case:?})");
    };
    let row = table.get(index).copied();
    assert_eq!(
        row,
        Some((source.line(), source.column())),
        "the failure's index selects the failing step's row ({case:?})",
    );
    assert_eq!(
        outcome.steps().get(index).map(StepOutcome::status),
        Some(StepStatus::Failed),
        "and that row is the step the run recorded as failed ({case:?})",
    );
}

/// A plan keeps the scenario's document apart from its steps' documents (SRC-5).
///
/// The builder names the scenario document; each invocation supplies its own
/// location, so a frontend can write a scenario in one document and locate its
/// steps in another. The outcome and the fold must report both. The
/// direct-construction row in `runner/tests/outcome/fold_source` cannot show
/// this, because it never runs a plan.
#[test]
fn a_plan_keeps_the_scenario_and_step_documents_apart() {
    const SCENARIO_PATH: &str = "notes/split-plan.md";
    const STEP_PATH: &str = "spec/split-steps.toml";
    let step_location = SourceLocation::new_static(STEP_PATH, 7, Some(2));
    let plan = ScenarioPlanBuilder::new("Split documents", SCENARIO_PATH)
        .step(StepInvocation::new(StepKeyword::Then, steps::FAILS).at(step_location))
        .build();
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));

    assert_eq!(
        outcome.scenario_path(),
        SCENARIO_PATH,
        "the outcome names the plan's scenario document",
    );
    assert_eq!(
        outcome.terminal_source().map(SourceLocation::path),
        Some(STEP_PATH),
        "the terminal source keeps the step's document",
    );

    let Err(folded) = outcome.into_harness_result() else {
        panic!("the failing step must fold to a failure");
    };
    assert_eq!(
        folded.scenario_path(),
        SCENARIO_PATH,
        "the folded failure names the plan's scenario document",
    );
    assert_eq!(
        folded.step_source().map(SourceLocation::path),
        Some(STEP_PATH),
        "the folded failure keeps the step's document",
    );
}
