//! SRC-1..SRC-6, SRC-9, and SRC-10 over generated plans.
//!
//! The executed-run table in `runner_sources` enumerates every terminal kind,
//! runner, and coordinate shape. What it cannot enumerate is the open-ended
//! sequence dimension: where the terminal falls, how many invocations follow it
//! as bypassed, and which of them carry a coordinate. This file draws those
//! from the same nine-kind vocabulary the sequence suite uses, with an added
//! coordinate shape per invocation, and checks the source invariants a run at a
//! time.
//!
//! # Fixed seed and exact floors
//!
//! The case budget is the suite's [`CASES`](super::sequence::CASES) and the
//! seed is fixed, so the classification counts are deterministic. The floors in
//! [`the_generator_reaches_every_source_class_often_enough`] were measured under
//! that seed rather than guessed; a class below its floor is a generator defect
//! to fix, not a floor to lower.
//!
//! # Negative controls
//!
//! Every assertion here goes through one of the predicate helpers below, and
//! `source_controls` feeds each a corrupted value and requires it to object. A
//! helper changed to return `None` unconditionally would pass these properties
//! and fail the controls.

use std::cell::RefCell;

use proptest::{
    prelude::*,
    test_runner::{Config, RngSeed, TestRunner},
};
use rstest_bdd::runner::{
    FailureKind,
    FailureSite,
    ScenarioFailure,
    ScenarioOutcome,
    ScenarioSkip,
    ScenarioStatus,
    SourceLocation,
    StepStatus,
    ValueFate,
};

use super::sequence::{
    CASES,
    Run,
    located::{
        LocatedCase,
        LocatedStep,
        SOURCE,
        Shape,
        TerminalClass,
        located_case,
        run_case_located,
        run_case_located_async,
        terminal_class,
    },
};

/// The fixed seed every source property runs under.
///
/// Chosen by the plan's item number, and fixed so the floors below are exact.
const SEED: u64 = 0x13_01_02;

/// Drive `body` over the located strategy with the pinned budget and seed.
fn check_located(body: impl FnMut(&LocatedCase) -> Result<(), TestCaseError>) {
    let mut runner = TestRunner::new(Config {
        cases: CASES,
        rng_seed: RngSeed::Fixed(SEED),
        ..Config::default()
    });
    let body = RefCell::new(body);
    let result = runner.run(&located_case(), |case| body.borrow_mut()(&case));
    assert!(result.is_ok(), "the property failed: {result:?}");
}

/// A mismatch between the location a plan supplied and the one reported, if any.
#[must_use]
pub(crate) fn location_mismatch(
    expected: Option<&SourceLocation>,
    actual: Option<&SourceLocation>,
) -> Option<String> {
    (expected != actual)
        .then(|| format!("expected the supplied location {expected:?}, got {actual:?}"))
}

/// A mismatch between the plan's scenario identity and the one reported, if any.
#[must_use]
pub(crate) fn identity_mismatch(
    expected_path: &str,
    expected_line: Option<u32>,
    actual_path: &str,
    actual_line: Option<u32>,
) -> Option<String> {
    (expected_path != actual_path || expected_line != actual_line).then(|| {
        format!(
            "expected the scenario identity {expected_path}:{expected_line:?}, got {actual_path}:{actual_line:?}"
        )
    })
}

/// Check every source claim one run makes (SRC-1..SRC-5, SRC-9).
pub(crate) fn check_sourced(case: &LocatedCase, run: &Run) -> Result<(), TestCaseError> {
    let outcome = &run.outcome;
    let expected = case.expected_locations();

    for (index, record) in outcome.steps().iter().enumerate() {
        let supplied = expected.get(index).and_then(Option::as_ref);
        if let Some(violation) = location_mismatch(supplied, record.source()) {
            prop_assert!(false, "record {index} lost its location: {violation}");
        }
    }

    if outcome.status() != ScenarioStatus::Passed {
        prop_assert!(
            outcome.skip().is_some() != outcome.failure().is_some(),
            "exactly one of skip and failure must be present when the status is {:?}",
            outcome.status(),
        );
    }

    if let Some(terminal) = run.terminal_index() {
        let supplied = expected.get(terminal).and_then(Option::as_ref);
        if let Some(violation) = location_mismatch(supplied, outcome.terminal_source()) {
            prop_assert!(false, "the terminal source is wrong: {violation}");
        }
        let side = outcome
            .skip()
            .and_then(ScenarioSkip::source)
            .or_else(|| outcome.failure().and_then(ScenarioFailure::step_source));
        if let Some(violation) = location_mismatch(supplied, side) {
            prop_assert!(
                false,
                "the terminal record disagrees with the record list: {violation}"
            );
        }
    }

    // SRC-9: a failure's step index joins the frontend's own table to the
    // coordinates the plan supplied.
    if let Some(failure) = outcome.failure() {
        let site = failure.site();
        if let FailureSite::Step(index) = site {
            let from_table = expected.get(index).and_then(Option::as_ref);
            if let Some(violation) = location_mismatch(from_table, failure.step_source()) {
                prop_assert!(
                    false,
                    "the failure's index does not join the table: {violation}"
                );
            }
        }
    }

    if let Some(violation) = identity_mismatch(
        SOURCE,
        case.scenario_line,
        outcome.scenario_path(),
        outcome.scenario_line(),
    ) {
        prop_assert!(false, "the outcome lost its scenario identity: {violation}");
    }

    // SRC-4: the fold moves the terminal location and the identity onto the
    // failure it produces.
    if let Err(failure) = outcome.clone().into_harness_result() {
        if let Some(violation) = location_mismatch(outcome.terminal_source(), failure.step_source())
        {
            prop_assert!(false, "the fold changed the terminal location: {violation}");
        }
        if let Some(violation) = identity_mismatch(
            SOURCE,
            case.scenario_line,
            failure.scenario_path(),
            failure.scenario_line(),
        ) {
            prop_assert!(false, "the fold changed the scenario identity: {violation}");
        }
    }

    Ok(())
}

/// The source claims hold over every generated run (SRC-1..SRC-5, SRC-9).
#[test]
fn a_generated_run_preserves_every_supplied_location() {
    check_located(|case| {
        let run = run_case_located(case);
        check_sourced(case, &run)
    });
}

/// Both runners produce equal located outcomes (SRC-6).
#[test]
fn both_runners_agree_with_locations() {
    check_located(|case| {
        let sync = run_case_located(case);
        let asynchronous = run_case_located_async(case);
        prop_assert_eq!(
            sync,
            asynchronous,
            "the runners must agree on the whole outcome, sources included",
        );
        Ok(())
    });
}

/// Removing every location changes nothing but the locations (SRC-10).
#[test]
fn removing_locations_changes_nothing_else() {
    check_located(|case| {
        let located = run_case_located(case);
        let stripped = LocatedCase {
            steps: case
                .steps
                .iter()
                .map(|step| LocatedStep {
                    step: step.step.clone(),
                    shape: Shape::Absent,
                })
                .collect(),
            scenario_line: None,
            ..case.clone()
        };
        let plain = run_case_located(&stripped);
        prop_assert_eq!(
            projection(&located.outcome),
            projection(&plain.outcome),
            "only the source fields may change when the coordinates are removed",
        );
        Ok(())
    });
}

/// Every status, index, record, skip message, and failure kind, without sources.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Projection {
    /// The terminal status.
    status: ScenarioStatus,
    /// One entry per record, in plan order.
    steps: Vec<StepView>,
    /// The terminal skip's index, message, and resolved policy.
    skip: Option<(usize, Option<String>, bool, bool)>,
    /// The terminal failure's site and classification.
    failure: Option<(FailureSite, Option<FailureKind>)>,
}

/// One record's non-source fields.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StepView {
    /// The invocation's index.
    index: usize,
    /// What happened to it.
    status: StepStatus,
    /// The reason it skipped, when it did.
    skip_message: Option<String>,
    /// The classification of its failure, when it failed.
    failure_kind: Option<FailureKind>,
    /// What became of its returned value, when it returned one.
    value: Option<ValueFate>,
}

/// Project an outcome onto everything except source identity.
fn projection(outcome: &ScenarioOutcome) -> Projection {
    Projection {
        status: outcome.status(),
        steps: outcome
            .steps()
            .iter()
            .map(|record| StepView {
                index: record.index(),
                status: record.status(),
                skip_message: record.skip_message().map(str::to_owned),
                failure_kind: record.failure_kind(),
                value: record.value_insertion(),
            })
            .collect(),
        skip: outcome.skip().map(|skip| {
            (
                skip.at(),
                skip.message().map(str::to_owned),
                skip.allow_skipped(),
                skip.forced_failure(),
            )
        }),
        failure: outcome
            .failure()
            .map(|failure| (failure.site(), failure.error().map(FailureKind::of))),
    }
}

/// The classes the source generator's non-vacuity claim names.
#[derive(Debug, Default)]
struct LocatedWitnesses {
    /// How many cases were classified.
    cases: usize,
    /// The terminal class of every run, with [`TerminalClass::None`] for a
    /// run that exhausted its steps.
    terminals: Vec<TerminalClass>,
    /// The coordinate shape of the terminal invocation, where one exists.
    terminal_shapes: Vec<Shape>,
    /// How many runs recorded a permitted skip.
    permitted_skips: usize,
    /// How many runs recorded a forced skip.
    forced_skips: usize,
    /// How many generated plans were empty.
    empty_plans: usize,
    /// How many terminals fell at index zero.
    first: usize,
    /// How many terminals fell strictly between the first and last index.
    middle: usize,
    /// How many terminals fell at the last index.
    last: usize,
    /// How many plans recorded a scenario line.
    with_line: usize,
    /// How many plans recorded none.
    without_line: usize,
}

impl LocatedWitnesses {
    /// Fold one case and its run in.
    fn record(&mut self, case: &LocatedCase, run: &Run) {
        self.cases += 1;
        self.empty_plans += usize::from(case.steps.is_empty());
        match case.scenario_line {
            Some(_) => self.with_line += 1,
            None => self.without_line += 1,
        }
        if let Some(skip) = run.outcome.skip() {
            if skip.forced_failure() {
                self.forced_skips += 1;
            } else {
                self.permitted_skips += 1;
            }
        }
        let Some(terminal) = run.terminal_index() else {
            self.terminals.push(TerminalClass::None);
            return;
        };
        self.terminals.push(terminal_class(&run.outcome));
        if let Some(located) = case.steps.get(terminal) {
            self.terminal_shapes.push(located.shape);
        }
        if terminal == 0 {
            self.first += 1;
        }
        if terminal + 1 == case.steps.len() {
            self.last += 1;
        }
        if terminal > 0 && terminal + 1 < case.steps.len() {
            self.middle += 1;
        }
    }

    /// Assert every named class was reached at least `floor` times.
    fn assert_floors(&self, floor: usize) {
        for class in [
            TerminalClass::None,
            TerminalClass::Skip,
            TerminalClass::HandlerError,
            TerminalClass::Undefined,
            TerminalClass::MissingFixture,
            TerminalClass::Panic,
        ] {
            let seen = self
                .terminals
                .iter()
                .filter(|terminal| **terminal == class)
                .count();
            assert!(
                seen >= floor,
                "the generator produced {seen} runs ending {class:?}, below the floor of {floor}; it classified {cases} cases",
                cases = self.cases,
            );
        }
        for shape in Shape::ALL {
            let seen = self
                .terminal_shapes
                .iter()
                .filter(|candidate| **candidate == shape)
                .count();
            assert!(
                seen >= floor,
                "the generator produced {seen} terminals with shape {shape:?}, below the floor of {floor}",
            );
        }
        for (label, seen) in [
            ("permitted skip", self.permitted_skips),
            ("forced skip", self.forced_skips),
            ("empty plan", self.empty_plans),
            ("terminal at the first index", self.first),
            ("terminal in the middle", self.middle),
            ("terminal at the last index", self.last),
            ("scenario line present", self.with_line),
            ("scenario line absent", self.without_line),
        ] {
            assert!(
                seen >= floor,
                "the generator produced {seen} cases with a {label}, below the floor of {floor}",
            );
        }
    }
}

/// The generator reaches every source class often enough to be a property.
#[test]
fn the_generator_reaches_every_source_class_often_enough() {
    let mut witnesses = LocatedWitnesses::default();
    check_located(|case| {
        let run = run_case_located(case);
        witnesses.record(case, &run);
        Ok(())
    });
    witnesses.assert_floors(FLOOR);
}

/// The minimum occurrences each source class must reach.
///
/// Measured under [`SEED`] and the pinned case budget; see the module note.
const FLOOR: usize = 3;
