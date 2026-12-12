//! The Gherkin bindings for `features/runner_sources.feature`.
//!
//! The scenarios are executed by the existing macro path, exactly as the
//! sibling `parser_neutral_runner` suite does, while the plans they build are
//! run through the parser-neutral runner. That asymmetry is what stops a green
//! result from merely proving the runner agrees with itself.
//!
//! # Where the state lives
//!
//! The plan under construction and the outcomes are the shared
//! [`Bench`](super::support::Bench) from the sibling suite, reached through the
//! same `#[path]` include. The fold's failure has its own fixture, `folded`,
//! rather than a field on `Bench`: the sibling binary never folds, so a field
//! there would be dead code in that binary and would fail its `-D warnings`
//! build for a reason unrelated to its own tests.
//!
//! # Why the fold step clones
//!
//! `into_harness_result` consumes the outcome, and scenario one asserts a
//! bypassed record *after* folding. Cloning the outcome into the fold keeps the
//! stored value readable; the clone is the value under test for every accessor
//! the `Then` steps read.

use std::{cell::RefCell, panic::AssertUnwindSafe};

use rstest::fixture;
use rstest_bdd::{
    StepContext,
    runner::{
        ScenarioFailure,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        SourceLocation,
        StepInvocation,
        StepStatus,
        run_scenario,
        run_scenario_async,
    },
};
use rstest_bdd_macros::{given, then, when};

use super::support::{Bench, step_text};

/// The fixture a source scenario takes alongside the bench.
///
/// A `RefCell` of the fold's failure, matching the shape of the shared
/// `bench` fixture: a scenario takes it by value and its steps take `&`.
///
/// The expansion-lint allowance is the same one `support::bench` carries: the
/// macro wraps the body in a way that trips `unused_braces` when rustfmt
/// writes the function on one line.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
pub(crate) fn folded() -> RefCell<Option<ScenarioFailure>> { RefCell::new(None) }

/// Start a plan with no scenario line.
#[given("a plan named {name:string} sourced from {source:string}")]
fn a_plan_named(bench: &RefCell<Bench>, name: String, source: String) {
    let mut bench = bench.borrow_mut();
    bench.plan = Some(ScenarioPlanBuilder::new(name, source).build());
}

/// Start a plan whose scenario declaration is at `line`.
#[given("a plan named {name:string} sourced from {source:string} at line {line:u32}")]
fn a_plan_named_at_line(bench: &RefCell<Bench>, name: String, source: String, line: u32) {
    let mut bench = bench.borrow_mut();
    bench.plan = Some(ScenarioPlanBuilder::new(name, source).at_line(line).build());
}

/// Append a located step of the named role to the plan under construction.
#[given("the plan has a {role} step at line {line:u32} column {column:u32}")]
fn the_plan_has_a_located_step(bench: &RefCell<Bench>, role: String, line: u32, column: u32) {
    let (text, keyword) = step_text(&role);
    extend(bench, |plan| {
        let location = SourceLocation::new(plan.source().to_owned(), line, Some(column));
        StepInvocation::new(keyword, text).at(location)
    });
}

/// Append the suite's failing step with no location at all.
#[given("the plan has a failing step without a location")]
fn the_plan_has_an_unlocated_failing_step(bench: &RefCell<Bench>) {
    let (text, keyword) = step_text("failing");
    extend(bench, |_| StepInvocation::new(keyword, text));
}

/// Resolve the scope's skip policy as one that fails the suite.
#[given("skipped steps fail the suite")]
fn skipped_steps_fail_the_suite(bench: &RefCell<Bench>) {
    bench.borrow_mut().fail_on_skipped = true;
}

/// Run the plan synchronously, keeping the outcome.
#[when("the plan is executed synchronously")]
fn the_plan_is_executed_synchronously(bench: &RefCell<Bench>) {
    let mut bench = bench.borrow_mut();
    let Some(plan) = bench.plan.take() else {
        panic!("the scenario must build a plan before executing it");
    };
    let fail_on_skipped = bench.fail_on_skipped;
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(fail_on_skipped);
    let caught = std::panic::catch_unwind(AssertUnwindSafe(|| run_scenario(&plan, scope)));
    bench.unwound = caught.is_err();
    bench.outcome = caught.ok();
}

/// Run the plan asynchronously on a current-thread runtime, keeping the outcome.
#[when("the plan is executed asynchronously")]
fn the_plan_is_executed_asynchronously(bench: &RefCell<Bench>) {
    let mut bench = bench.borrow_mut();
    let Some(plan) = bench.plan.take() else {
        panic!("the scenario must build a plan before executing it");
    };
    let fail_on_skipped = bench.fail_on_skipped;
    let caught = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let built = tokio::runtime::Builder::new_current_thread().build();
        let Ok(runtime) = built else {
            panic!("a current-thread runtime must be constructible: {built:?}");
        };
        let mut ctx = StepContext::default();
        runtime.block_on(run_scenario_async(
            &plan,
            ScenarioScope::new(&mut ctx).with_skip_policy(fail_on_skipped),
        ))
    }));
    bench.unwound = caught.is_err();
    bench.async_outcome = caught.ok();
}

/// Run the plan through both runners, keeping both outcomes.
#[when("the plan is executed through both runners")]
fn the_plan_is_executed_through_both_runners(bench: &RefCell<Bench>) {
    let mut bench = bench.borrow_mut();
    let Some(plan) = bench.plan.take() else {
        panic!("the scenario must build a plan before executing it");
    };
    let fail_on_skipped = bench.fail_on_skipped;
    let caught = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let mut sync_ctx = StepContext::default();
        let sync_outcome = run_scenario(
            &plan,
            ScenarioScope::new(&mut sync_ctx).with_skip_policy(fail_on_skipped),
        );
        let built = tokio::runtime::Builder::new_current_thread().build();
        let Ok(runtime) = built else {
            panic!("a current-thread runtime must be constructible: {built:?}");
        };
        let mut async_ctx = StepContext::default();
        let async_outcome = runtime.block_on(run_scenario_async(
            &plan,
            ScenarioScope::new(&mut async_ctx).with_skip_policy(fail_on_skipped),
        ));
        (sync_outcome, async_outcome)
    }));
    bench.unwound = caught.is_err();
    if let Ok((sync_outcome, async_outcome)) = caught {
        bench.outcome = Some(sync_outcome);
        bench.async_outcome = Some(async_outcome);
    }
}

/// Fold the run's outcome, keeping the failure it produces.
#[when("the outcome is folded for the harness")]
fn the_outcome_is_folded(bench: &RefCell<Bench>, folded: &RefCell<Option<ScenarioFailure>>) {
    let bench = bench.borrow();
    let outcome = bench
        .outcome
        .clone()
        .or_else(|| bench.async_outcome.clone());
    let Some(outcome) = outcome else {
        panic!("a `When` step must have produced an outcome to fold");
    };
    match outcome.into_harness_result() {
        Ok(()) => panic!("the source-identity scenarios fold to a failure by construction"),
        Err(failure) => *folded.borrow_mut() = Some(failure),
    }
}

/// Assert the folded failure's step-level location.
#[then("the failure reports {path:string} at line {line:u32} column {column:u32}")]
fn the_failure_reports(
    folded: &RefCell<Option<ScenarioFailure>>,
    path: String,
    line: u32,
    column: u32,
) {
    let folded = folded.borrow();
    let Some(failure) = folded.as_ref() else {
        panic!("the scenario must fold an outcome before reading its failure");
    };
    let Some(source) = failure.step_source() else {
        panic!("the folded failure must carry the terminal step's location");
    };
    assert_eq!(
        source.path(),
        path.as_str(),
        "the failure reports the plan's path",
    );
    assert_eq!(source.line(), line, "and the plan's one-based line");
    assert_eq!(
        source.column(),
        Some(column),
        "and the one-based column the plan supplied",
    );
}

/// Assert a bypassed record's own location in the synchronously run outcome.
#[then("step {index:usize} is recorded as bypassed at line {line:u32} column {column:u32}")]
fn step_is_recorded_as_bypassed(bench: &RefCell<Bench>, index: usize, line: u32, column: u32) {
    let bench = bench.borrow();
    let Some(outcome) = bench.outcome.as_ref() else {
        panic!("the scenario must execute a plan before reading its records");
    };
    let Some(record) = outcome.steps().get(index) else {
        panic!("the plan must contain the record the scenario names");
    };
    assert_eq!(
        record.status(),
        StepStatus::Bypassed,
        "the invocation after the terminal is bypassed",
    );
    let Some(source) = record.source() else {
        panic!("the bypassed record was built with a location");
    };
    assert_eq!(source.path(), outcome.scenario_path(), "the record's path");
    assert_eq!(source.line(), line, "the record's own line");
    assert_eq!(source.column(), Some(column), "the record's own column");
}

/// Assert both runners' unfolded outcomes report the same location.
#[then("both outcomes report {path:string} at line {line:u32} column {column:u32}")]
fn both_outcomes_report(bench: &RefCell<Bench>, path: String, line: u32, column: u32) {
    let bench = bench.borrow();
    for outcome in [bench.outcome.as_ref(), bench.async_outcome.as_ref()] {
        let Some(outcome) = outcome else {
            panic!("the scenario must execute through both runners");
        };
        let Some(source) = outcome.failure().and_then(ScenarioFailure::step_source) else {
            panic!("a failed run's failure must carry its step location");
        };
        assert_eq!(
            source.path(),
            path.as_str(),
            "the failure reports the plan's path",
        );
        assert_eq!(source.line(), line, "and the plan's line");
        assert_eq!(source.column(), Some(column), "and the plan's column");
    }
}

/// Assert the folded failure names `path` and carries `line`.
///
/// Shared by the two Gherkin steps below: their patterns differ only in whether
/// a line is supplied, and two copies of the assertions would let the line and
/// no-line cases drift apart.
fn assert_names(folded: &RefCell<Option<ScenarioFailure>>, path: &str, line: Option<u32>) {
    let folded = folded.borrow();
    let Some(failure) = folded.as_ref() else {
        panic!("the scenario must fold an outcome before reading its failure");
    };
    assert_eq!(
        failure.scenario_path(),
        path,
        "the failure names the document"
    );
    assert_eq!(
        failure.scenario_line(),
        line,
        "and carries exactly the scenario line the plan recorded",
    );
}

/// Assert the folded failure's scenario identity includes the line.
#[then("the failure names {path:string} at scenario line {line:u32}")]
fn the_failure_names_at_line(folded: &RefCell<Option<ScenarioFailure>>, path: String, line: u32) {
    assert_names(folded, path.as_str(), Some(line));
}

/// Assert the folded failure's scenario identity has no line.
#[then("the failure names {path:string} with no scenario line")]
fn the_failure_names_without_line(folded: &RefCell<Option<ScenarioFailure>>, path: String) {
    assert_names(folded, path.as_str(), None);
}

/// Assert the folded failure carries no step-level location.
#[then("the failure reports no step location")]
fn the_failure_reports_no_step_location(folded: &RefCell<Option<ScenarioFailure>>) {
    let folded = folded.borrow();
    let Some(failure) = folded.as_ref() else {
        panic!("the scenario must fold an outcome before reading its failure");
    };
    assert_eq!(
        failure.step_source(),
        None,
        "a failure with no located step must not report one",
    );
}

/// Append one invocation to the plan under construction.
fn extend(bench: &RefCell<Bench>, build: impl FnOnce(&ScenarioPlan) -> StepInvocation) {
    let mut bench = bench.borrow_mut();
    let Some(plan) = bench.plan.take() else {
        panic!("the plan must be started before steps are added to it");
    };
    let invocation = build(&plan);
    bench.plan = Some(super::support::reopen(&plan).step(invocation).build());
}
