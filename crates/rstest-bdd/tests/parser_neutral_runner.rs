//! The plan's three behavioural scenarios for parser-neutral execution.
//!
//! The steps below build a plan through the new API and run it through
//! `run_scenario`, while the scenarios *themselves* are executed by the
//! existing, unmigrated macro path. That asymmetry is deliberate and it is what
//! keeps the test honest: if the new runner were used to run its own test, a
//! green result would say only that the runner agrees with itself.
//!
//! # The third scenario and the second runner
//!
//! "The asynchronous runner agrees with the synchronous runner" landed with
//! EP-M3, alongside its siblings in `runner_sequence_props.rs`, because it
//! could not be bound before `run_scenario_async` existed: its `When` step
//! would not have compiled. It asserts equality of the *whole* outcome rather
//! than of a status or a step count, and it is deliberately the weaker of the
//! two INV-5 artefacts — the property suite covers generated plans, this one
//! covers a plan a human named, including a returning step whose value fate
//! must match. Both are kept because the property is only as good as its
//! generator, and a reader checking "does the async runner agree" should be
//! able to read one plan and see for themselves.
//!
//! # Why the async arm needs a runtime here but not in `cancel.rs`
//!
//! This suite's steps are ordinary `Sync`-mode registrations, so
//! `execute_step_async` runs their handlers synchronously and never touches
//! Tokio — the future it returns is ready on its first poll. But
//! `run_scenario_async` is still an `async fn`, and this step is a synchronous
//! `fn` that has to produce an outcome from it, so something must drive the
//! future to completion. A current-thread runtime is the honest tool: it is
//! what a caller would really use, and it is what makes this scenario evidence
//! about the *shipping* path rather than about a hand-rolled poll loop. The
//! poll loop is `cancel.rs`'s subject, and it lives there because cancellation
//! is only observable if the test owns the polls.
//!
//! # State between steps
//!
//! The plan is built up by three steps and consumed by a fourth, so it is held
//! in a `RefCell<Option<ScenarioPlan>>` fixture rather than passed between step
//! functions — the state is a Rust value this suite constructs, not a step
//! parameter, and threading it through the parameter system would make the
//! `Given` steps describe a context they do not own. The fixture, the steps
//! that fill it, and the accessors that read it are in the `support` submodule,
//! because the parent is at the 400-line cap without them.

use std::{cell::RefCell, panic::AssertUnwindSafe};

use rstest_bdd::{
    StepContext,
    runner::{
        FailureSite,
        ScenarioOutcome,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus,
        SourceLocation,
        StepOutcome,
        StepStatus,
        run_scenario,
        run_scenario_async,
    },
};
use rstest_bdd_macros::{given, scenario, then, when};

#[path = "parser_neutral_runner/support.rs"]
mod support;

use support::{Bench, bench, reopen, step_text};

#[given("a plan named {name:string} sourced from {source:string}")]
fn a_plan_named(bench: &RefCell<Bench>, name: String, source: String) {
    let mut bench = bench.borrow_mut();
    // A tag keyed to the source, so the rebuild below has something to carry:
    // `ScenarioPlan::tags` is otherwise always empty here, and a reconstruction
    // that dropped it would be indistinguishable from one that did not.
    //
    // No scenario line is recorded: a frontend is free to omit one, and the
    // source-identity scenarios distinguish "no line" from "some line".
    bench.plan = Some(
        ScenarioPlanBuilder::new(name, source.clone())
            .tag(format!("@source:{source}"))
            .build(),
    );
}

#[given("the plan has a {role} step at line {line:u32}")]
fn the_plan_has_a_step_at_line(bench: &RefCell<Bench>, role: String, line: u32) {
    let mut bench = bench.borrow_mut();
    let Some(plan) = bench.plan.take() else {
        panic!("`Given the plan has ...` must follow `Given a plan named ...`");
    };
    let (text, keyword) = step_text(&role);
    let rebuilt = reopen(&plan).step_at(keyword, text, line).build();
    assert_eq!(
        rebuilt.tags().collect::<Vec<_>>(),
        plan.tags().collect::<Vec<_>>(),
        concat!(
            "the rebuild must carry every tag the plan had; the seed reads the plan's own fields, so ",
            "a field it omits is lost without any other assertion noticing",
        ),
    );
    bench.plan = Some(rebuilt);
}

#[when("the plan is executed synchronously")]
fn the_plan_is_executed_synchronously(bench: &RefCell<Bench>) {
    let mut bench = bench.borrow_mut();
    let Some(plan) = bench.plan.take() else {
        panic!("the scenario must build a plan before executing it");
    };

    // The `catch_unwind` is the point of the step rather than scaffolding.
    // INV-17 claims a step panic is *returned*; a runner that let one unwind
    // would take this test binary down with it, and a `#[should_panic]` would
    // be satisfied by exactly that failure mode. Catching it here turns "did
    // not unwind" into something the next `Then` can assert, and leaves the
    // harness alive to report it.
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(bench.fail_on_skipped);
    let caught = std::panic::catch_unwind(AssertUnwindSafe(|| run_scenario(&plan, scope)));
    bench.unwound = caught.is_err();
    bench.outcome = caught.ok();
}

/// Run the plan through both runners and keep both outcomes.
///
/// The synchronous arm runs first and the asynchronous one second, each
/// against a *fresh* context. That is not incidental: `ScenarioScope`
/// deliberately does not support reusing one context across runs (see its
/// documentation — a reused context gives partial isolation, which is worse
/// than none), and reusing one here would make the two runs differ for a reason
/// that has nothing to do with which runner executed them.
///
/// Both arms are inside one `catch_unwind`, so an unwind in either fails the
/// same assertion. A runner that threw would otherwise take the test binary
/// down and produce a failure with no attribution.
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

        // A current-thread runtime with time and I/O *disabled*: the steps this
        // suite registers are `Sync`-mode, so no timer or reactor is ever
        // touched, and leaving them off means a future edit that introduced one
        // would fail here loudly instead of here mysteriously.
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

#[then("the outcome is skipped at step {index:usize}")]
fn the_outcome_is_skipped_at_step(bench: &RefCell<Bench>, index: usize) {
    let outcome = outcome(bench, WhichRunner::Sync);
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Skipped,
        "the plan's second step asks to be skipped, so the run is a skip",
    );
    let Some(skip) = outcome.skip() else {
        panic!("a skipped run carries a skip record: {outcome:?}");
    };
    assert_eq!(
        skip.at(),
        index,
        "the skip is recorded where it was raised, not where the plan ends",
    );
}

#[then("step {index:usize} is recorded as bypassed")]
fn step_is_recorded_as_bypassed(bench: &RefCell<Bench>, index: usize) {
    let outcome = outcome(bench, WhichRunner::Sync);
    assert_eq!(
        outcome.steps().get(index).map(StepOutcome::status),
        Some(StepStatus::Bypassed),
        concat!(
            "the step after the skip must be reported, not omitted; a frontend's report is built by ",
            "walking `steps()`",
        ),
    );
}

#[then("every recorded step reports its supplied source line")]
fn every_step_reports_its_source_line(bench: &RefCell<Bench>) {
    let outcome = outcome(bench, WhichRunner::Sync);
    let lines: Vec<Option<u32>> = outcome
        .steps()
        .iter()
        .map(|step| step.source().map(SourceLocation::line))
        .collect();
    assert_eq!(
        lines,
        vec![Some(12), Some(13), Some(14)],
        concat!(
            "each record carries the line its own invocation was built with — the feature supplies ",
            "three distinct ones so a runner that copied the plan's line, or renumbered from zero, ",
            "would fail here",
        ),
    );
}

#[then("the outcome is failed at step {index:usize}")]
fn the_outcome_is_failed_at_step(bench: &RefCell<Bench>, index: usize) {
    let outcome = outcome(bench, WhichRunner::Sync);
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Failed,
        "a step whose body panics ends the run as a failure",
    );
    assert_eq!(
        outcome
            .failure()
            .map(rstest_bdd::runner::ScenarioFailure::site),
        Some(FailureSite::Step(index)),
        "the failure's site is the invocation that ended the run",
    );
}

#[then("no panic was raised")]
fn no_panic_was_raised(bench: &RefCell<Bench>) {
    assert!(
        !bench.borrow().unwound,
        concat!(
            "the runner returned an outcome, so the step's panic did not reach the harness; a runner ",
            "that re-threw would be caught by the `When` step",
        ),
    );
}

#[then("folding the outcome for the harness yields an error")]
fn folding_yields_an_error(bench: &RefCell<Bench>) {
    let outcome = outcome(bench, WhichRunner::Sync);
    assert!(
        outcome.into_harness_result().is_err(),
        concat!(
            "the fold is what turns an outcome into a test result, and a failed run must not fold to ",
            "a pass",
        ),
    );
}

#[scenario(
    path = "tests/features/parser_neutral_runner.feature",
    name = "A plan from a Markdown source records every step"
)]
fn a_plan_from_a_markdown_source_records_every_step(#[from(bench)] _bench: RefCell<Bench>) {}

#[then("the two outcomes are equal")]
fn the_two_outcomes_are_equal(bench: &RefCell<Bench>) {
    // Both are taken before the assertion so that a mismatch reports two
    // outcomes rather than one and a panic.
    let sync = outcome(bench, WhichRunner::Sync);
    let asynchronous = outcome(bench, WhichRunner::Async);
    assert_eq!(
        sync, asynchronous,
        concat!(
            "INV-5: for a plan whose every step is registered in `StepExecutionMode::Both`, the two ",
            "runners must produce equal outcomes — compared whole, because a projection chosen by ",
            "this test could omit exactly the field that differs",
        ),
    );
}

#[then("neither runner unwound")]
fn neither_runner_unwound(bench: &RefCell<Bench>) {
    assert!(
        !bench.borrow().unwound,
        concat!(
            "both runners returned an outcome, so neither re-threw; a runner that unwound would have ",
            "been caught by the `When` step",
        ),
    );
}

#[scenario(
    path = "tests/features/parser_neutral_runner.feature",
    name = "A failing step returns an outcome rather than panicking"
)]
fn a_failing_step_returns_an_outcome_rather_than_panicking(#[from(bench)] _bench: RefCell<Bench>) {}

#[scenario(
    path = "tests/features/parser_neutral_runner.feature",
    name = "The asynchronous runner agrees with the synchronous runner"
)]
fn the_asynchronous_runner_agrees_with_the_synchronous_runner(
    #[from(bench)] _bench: RefCell<Bench>,
) {
}

/// Which runner's outcome a `Then` step is reading.
///
/// A selector rather than two accessors because the two differ only in which
/// [`Bench`] field they name. Two functions would be one precondition and one
/// failure message written twice, free to drift apart on the thing that matters
/// most here: both must distinguish "the runner returned no outcome" from "the
/// run unwound", and only one of those is the INV-17 violation.
#[derive(Clone, Copy)]
pub(crate) enum WhichRunner {
    /// The synchronous runner's outcome.
    Sync,
    /// The asynchronous runner's outcome.
    Async,
}

impl WhichRunner {
    /// This runner's outcome field on `bench`.
    fn of(self, bench: &Bench) -> Option<&ScenarioOutcome> {
        match self {
            Self::Sync => bench.outcome.as_ref(),
            Self::Async => bench.async_outcome.as_ref(),
        }
    }

    /// How the failure message names this runner's outcome.
    fn label(self) -> &'static str {
        match self {
            Self::Sync => "an outcome",
            Self::Async => "an asynchronous outcome",
        }
    }
}

/// The outcome the `When` step produced for `which`, or a report of what went
/// wrong.
///
/// The `unwound` check comes first and is an assertion, not a branch: a run
/// that unwound reports a failure through the outcome under INV-17, so reaching
/// a `Then` step with the flag set means the runner re-threw and the `When`
/// step's own `catch_unwind` recorded it.
pub(crate) fn outcome(bench: &RefCell<Bench>, which: WhichRunner) -> ScenarioOutcome {
    let bench = bench.borrow();
    assert!(
        !bench.unwound,
        "running the plan unwound; the runner must return a failure instead",
    );
    let Some(outcome) = which.of(&bench) else {
        panic!("the `When` step must have produced {}", which.label());
    };
    outcome.clone()
}
