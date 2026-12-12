//! Source fidelity on executed runs (RM-13.1.2-S1, SRC-1, SRC-2, SRC-6, SRC-8).
//!
//! Every row builds a plan through the public frontend API — a non-`.feature`
//! path, a one-based line, and optionally a one-based column per step — runs it
//! through a real runner against the real registry, and asserts that the
//! coordinates the plan supplied are the coordinates the outcome returns.
//!
//! # Why the rows are enumerated rather than sampled
//!
//! The shape space is finite: terminal kind {none, permitted skip, forced
//! skip, undefined, ambiguous, missing fixture, assertion, panic} × runner
//! {sync, async} × coordinate shape {line and column, line only, absent} is
//! 48 cells. A table can visit every one, so it does; the property suite next
//! door covers the open-ended sequence dimension instead.
//!
//! # Non-vacuity
//!
//! Each row asserts the terminal status and, for a failure, its classification
//! before reading any location. A row therefore cannot pass without reaching
//! its terminal, and the lines are ten apart with distinct columns so a record
//! carrying a neighbour's coordinate fails rather than coinciding.

#[path = "runner_sources/behaviour.rs"]
mod behaviour;
#[path = "runner_sources/cases.rs"]
mod cases;
#[path = "runner_sources/fold.rs"]
mod fold;
#[path = "runner_sources/steps.rs"]
mod steps;
#[path = "parser_neutral_runner/support.rs"]
mod support;

use std::cell::RefCell;

use behaviour::folded;
use cases::{Case, Runner, Shape, Terminal};
use googletest::prelude::{assert_that, eq};
use rstest::rstest;
use rstest_bdd::{
    StepContext,
    StepKeyword,
    runner::{
        FailureKind,
        FailureSite,
        ScenarioFailure,
        ScenarioOutcome,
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
use rstest_bdd_macros::scenario;
use support::{Bench, bench};

/// Every terminal kind keeps the supplied coordinate, through either runner.
///
/// The 48 rows are the product of the three `#[values]` lists. Each row also
/// asserts that the trailing invocation is recorded as bypassed, which is what
/// makes a stopped run's completeness observable rather than assumed.
#[rstest]
fn every_terminal_keeps_the_plans_locations(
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
    #[values(Runner::Sync, Runner::Async)] runner: Runner,
    #[values(Shape::LineAndColumn, Shape::LineOnly, Shape::Absent)] shape: Shape,
) {
    let case = Case::new(terminal, runner, shape);
    let outcome = case.run();

    assert_classification(&outcome, terminal, case);
    assert_records_keep_their_locations(&outcome, case);

    if terminal == Terminal::None {
        assert_clean_pass(&outcome, case);
        return;
    }

    let expected = case.expected_location(1);
    assert_eq!(
        outcome.terminal_source(),
        expected.as_ref(),
        "the terminal source is the terminal invocation's location ({case:?})",
    );
    if terminal.is_skip() {
        assert_skip_record(&outcome, expected.as_ref(), case);
    } else {
        assert_failure_record(&outcome, expected.as_ref(), case);
    }
    assert_bypassed(&outcome, case);
}

/// Assert the status and classification before any location is read.
fn assert_classification(outcome: &ScenarioOutcome, terminal: Terminal, case: Case) {
    assert_that!(outcome.status(), eq(terminal.expected_status()));
    assert_eq!(
        outcome.steps().len(),
        3,
        "every planned invocation is recorded ({case:?})",
    );
    if let Some(kind) = terminal.expected_kind() {
        assert_that!(
            outcome
                .failure()
                .and_then(ScenarioFailure::error)
                .map(FailureKind::of),
            eq(Some(kind))
        );
    }
    if terminal == Terminal::Ambiguous {
        let error = outcome.failure().and_then(ScenarioFailure::error);
        assert!(
            matches!(
                error,
                Some(rstest_bdd::ExecutionError::StepAmbiguous { .. })
            ),
            "the ambiguous fixture must resolve to StepAmbiguous, not merely to a failure classified `Other` ({case:?}): {error:?}",
        );
    }
}

/// Assert every record keeps the coordinate its own invocation supplied.
fn assert_records_keep_their_locations(outcome: &ScenarioOutcome, case: Case) {
    for (index, record) in outcome.steps().iter().enumerate() {
        assert_eq!(
            record.source(),
            case.expected_location(index).as_ref(),
            "step {index} must keep the location the plan supplied ({case:?})",
        );
    }
}

/// Assert a run that exhausted its steps has no terminal records.
fn assert_clean_pass(outcome: &ScenarioOutcome, case: Case) {
    assert!(
        outcome.skip().is_none(),
        "a clean pass has no skip record ({case:?})",
    );
    assert!(
        outcome.failure().is_none(),
        "a clean pass has no failure ({case:?})",
    );
    assert!(
        outcome.terminal_source().is_none(),
        "a run that exhausted its steps has no terminal event to locate ({case:?})",
    );
}

/// Assert the terminal skip carries the plan's own coordinate.
fn assert_skip_record(outcome: &ScenarioOutcome, expected: Option<&SourceLocation>, case: Case) {
    let Some(skip) = outcome.skip() else {
        panic!("a skipped run carries a skip record ({case:?})");
    };
    assert_eq!(
        skip.at(),
        1,
        "the skip names the invocation that raised it ({case:?})",
    );
    assert_eq!(
        skip.source(),
        expected,
        "the skip carries the plan's location, not a re-derived one ({case:?})",
    );
    assert!(
        outcome.failure().is_none(),
        "a skip stores no failure; the fold derives one ({case:?})",
    );
}

/// Assert the terminal failure is sited at the invocation that failed.
fn assert_failure_record(outcome: &ScenarioOutcome, expected: Option<&SourceLocation>, case: Case) {
    let Some(failure) = outcome.failure() else {
        panic!("a failed run carries a failure ({case:?})");
    };
    assert_eq!(
        failure.site(),
        FailureSite::Step(1),
        "the failure is sited at the terminal invocation ({case:?})",
    );
    assert_eq!(
        failure.step_source(),
        expected,
        "the failure carries the plan's own coordinate ({case:?})",
    );
    assert!(
        outcome.skip().is_none(),
        "a failed run stores no skip ({case:?})",
    );
}

/// Assert the invocation after the terminal is recorded as bypassed.
fn assert_bypassed(outcome: &ScenarioOutcome, case: Case) {
    assert_eq!(
        outcome.steps().get(2).map(StepOutcome::status),
        Some(StepStatus::Bypassed),
        "the invocation after the terminal is recorded as bypassed ({case:?})",
    );
}

/// The synchronous and asynchronous runners agree on the whole outcome (SRC-6).
///
/// Compared as whole values rather than projections: a projection chosen here
/// could omit exactly the field that differs, and the coordinates are part of
/// the value this table is about.
#[rstest]
fn both_runners_produce_equal_outcomes(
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
    #[values(Shape::LineAndColumn, Shape::LineOnly, Shape::Absent)] shape: Shape,
) {
    let sync = Case::new(terminal, Runner::Sync, shape).run();
    let asynchronous = Case::new(terminal, Runner::Async, shape).run();

    pretty_assertions::assert_eq!(
        sync,
        asynchronous,
        "SRC-6: the two runners must produce equal outcomes ({terminal:?}, {shape:?})",
    );
}

/// Paths and coordinates cross the runner byte-for-byte (SRC-8).
///
/// The `.feature` path is the row a normalizing implementation is most tempted
/// to treat specially; the `./` and backslash rows catch separator rewriting;
/// the spaces, the non-ASCII path, and the URN catch an implementation that
/// assumes an ASCII filesystem name. The coordinates at the boundaries catch a
/// renumbering from zero or a saturation to a smaller width.
#[rstest]
#[case::feature_path("tests/features/legacy.feature", 1, Some(1))]
#[case::dot_relative("./notes/./demo.md", 7, Some(3))]
#[case::backslashes("notes\\windows\\demo.md", 12, None)]
#[case::spaces("notes/a file with spaces.md", 43, Some(9))]
#[case::non_ascii_path("notes/日本語-é.md", 8, Some(2))]
#[case::urn("urn:example:doc-7", u32::MAX, Some(u32::MAX))]
fn paths_and_columns_are_preserved_verbatim(
    #[case] path: &'static str,
    #[case] line: u32,
    #[case] column: Option<u32>,
) {
    let location = SourceLocation::new_static(path, line, column);
    let plan = ScenarioPlanBuilder::new("Verbatim", path)
        .step(StepInvocation::new(StepKeyword::Given, steps::SKIPS).at(location.clone()))
        .build();
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
    let outcome = run_scenario(&plan, scope);

    assert_that!(outcome.status(), eq(ScenarioStatus::Skipped));
    assert_eq!(
        outcome.terminal_source(),
        Some(&location),
        "the supplied path, line, and column must round-trip unchanged; got {outcome:?}",
    );
    assert_eq!(
        outcome.steps().first().and_then(StepOutcome::source),
        Some(&location),
        "the per-step record must return the same coordinate as the terminal; got {outcome:?}",
    );
}

/// A column is a count of scalar values, and the runner never recomputes it.
///
/// The fixture line puts `é` and an emoji before the step text. A frontend that
/// converted a byte offset to a column with `chars().count() + 1` supplies 5,
/// while a byte-counting implementation would derive 9. The runner has no way
/// to detect the confusion (the path is opaque), so this test pins that it
/// stores what it was given rather than deriving anything from the text.
#[test]
fn a_column_measured_in_scalar_values_is_not_recomputed() {
    let line_text = "é 😀 Given a runner-sources step skips";
    let Some(byte) = line_text.find("Given") else {
        panic!("the fixture line must contain the step keyword");
    };
    let prefix_chars = line_text
        .get(..byte)
        .map_or(0, |prefix| prefix.chars().count());
    let column = u32::try_from(prefix_chars + 1).unwrap_or(u32::MAX);
    assert_eq!(
        column, 5,
        "the fixture must place the step at column five in scalar values",
    );

    let location = SourceLocation::new_static("notes/unlocated.md", 3, Some(column));
    let plan = ScenarioPlanBuilder::new("Scalar columns", "notes/unlocated.md")
        .step(StepInvocation::new(StepKeyword::Given, steps::SKIPS).at(location.clone()))
        .build();
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
    let outcome = run_scenario(&plan, scope);

    assert_that!(outcome.status(), eq(ScenarioStatus::Skipped));
    assert_eq!(
        outcome.terminal_source().and_then(SourceLocation::column),
        Some(5),
        "the runner must store the scalar-value column as given; got {outcome:?}",
    );
    assert_eq!(
        outcome.terminal_source(),
        Some(&location),
        "and return the whole supplied location unchanged; got {outcome:?}",
    );
}

#[scenario(
    path = "tests/features/runner_sources.feature",
    name = "A failing step keeps its line and column after folding"
)]
fn a_failing_step_keeps_its_line_and_column_after_folding(
    #[from(bench)] _bench: RefCell<Bench>,
    #[from(folded)] _folded: RefCell<Option<ScenarioFailure>>,
) {
}

#[scenario(
    path = "tests/features/runner_sources.feature",
    name = "A forced skip keeps its location after folding"
)]
fn a_forced_skip_keeps_its_location_after_folding(
    #[from(bench)] _bench: RefCell<Bench>,
    #[from(folded)] _folded: RefCell<Option<ScenarioFailure>>,
) {
}

#[scenario(
    path = "tests/features/runner_sources.feature",
    name = "An undefined step reports where it was written"
)]
fn an_undefined_step_reports_where_it_was_written(
    #[from(bench)] _bench: RefCell<Bench>,
    #[from(folded)] _folded: RefCell<Option<ScenarioFailure>>,
) {
}

#[scenario(
    path = "tests/features/runner_sources.feature",
    name = "An empty plan names its own document"
)]
fn an_empty_plan_names_its_own_document(
    #[from(bench)] _bench: RefCell<Bench>,
    #[from(folded)] _folded: RefCell<Option<ScenarioFailure>>,
) {
}

#[scenario(
    path = "tests/features/runner_sources.feature",
    name = "A step without a location still names its document"
)]
fn a_step_without_a_location_still_names_its_document(
    #[from(bench)] _bench: RefCell<Bench>,
    #[from(folded)] _folded: RefCell<Option<ScenarioFailure>>,
) {
}
