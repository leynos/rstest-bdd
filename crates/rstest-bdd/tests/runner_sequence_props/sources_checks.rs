//! The source predicates and the one-run check.
//!
//! Split from `sources` to keep every module inside the repository's line
//! budget. This file owns the vocabulary the properties and the corruption
//! controls share: the two mismatch predicates, the driver that runs a
//! property over the located strategy, and [`check_sourced`], which composes
//! the individual checks.
//!
//! # Negative controls
//!
//! Every assertion here goes through one of the predicate helpers, and
//! `source_controls` feeds each a corrupted value and requires it to object. A
//! helper changed to return `None` unconditionally would pass the properties
//! and fail the controls.

use std::cell::RefCell;

use proptest::{
    prelude::*,
    test_runner::{Config, RngSeed, TestRunner},
};
use rstest_bdd::runner::{
    FailureSite,
    ScenarioFailure,
    ScenarioOutcome,
    ScenarioSkip,
    ScenarioStatus,
    SourceLocation,
};

use super::sequence::{
    CASES,
    Run,
    located::{LocatedCase, SOURCE, located_case},
};

/// The fixed seed every source property runs under.
///
/// Chosen by the plan's item number, and fixed so the floors in
/// `sources_witnesses` are exact.
const SEED: u64 = 0x13_01_02;

/// Drive `body` over the located strategy with the pinned budget and seed.
pub(crate) fn check_located(body: impl FnMut(&LocatedCase) -> Result<(), TestCaseError>) {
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
    let expected = case.expected_locations();
    check_records(&run.outcome, &expected)?;
    check_terminal_exclusivity(&run.outcome)?;
    if let Some(terminal) = run.terminal_index() {
        check_terminal(&run.outcome, &expected, terminal)?;
    }
    check_join_key(&run.outcome, &expected)?;
    check_identity(case, &run.outcome)?;
    check_fold(case, &run.outcome)?;
    Ok(())
}

/// Every record keeps the coordinate its own invocation supplied.
fn check_records(
    outcome: &ScenarioOutcome,
    expected: &[Option<SourceLocation>],
) -> Result<(), TestCaseError> {
    for (index, record) in outcome.steps().iter().enumerate() {
        let supplied = expected.get(index).and_then(Option::as_ref);
        if let Some(violation) = location_mismatch(supplied, record.source()) {
            prop_assert!(false, "record {index} lost its location: {violation}");
        }
    }
    Ok(())
}

/// A stopped run carries exactly one terminal record.
fn check_terminal_exclusivity(outcome: &ScenarioOutcome) -> Result<(), TestCaseError> {
    if outcome.status() != ScenarioStatus::Passed {
        prop_assert!(
            outcome.skip().is_some() != outcome.failure().is_some(),
            "exactly one of skip and failure must be present when the status is {:?}",
            outcome.status(),
        );
    }
    Ok(())
}

/// The terminal records agree with each other and with the plan.
fn check_terminal(
    outcome: &ScenarioOutcome,
    expected: &[Option<SourceLocation>],
    terminal: usize,
) -> Result<(), TestCaseError> {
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
    Ok(())
}

/// SRC-9: the failure's index joins the frontend's own table.
fn check_join_key(
    outcome: &ScenarioOutcome,
    expected: &[Option<SourceLocation>],
) -> Result<(), TestCaseError> {
    let Some(failure) = outcome.failure() else {
        return Ok(());
    };
    let FailureSite::Step(index) = failure.site() else {
        return Ok(());
    };
    let from_table = expected.get(index).and_then(Option::as_ref);
    if let Some(violation) = location_mismatch(from_table, failure.step_source()) {
        prop_assert!(
            false,
            "the failure's index does not join the table: {violation}"
        );
    }
    Ok(())
}

/// Every status carries the plan's scenario identity (SRC-5).
fn check_identity(case: &LocatedCase, outcome: &ScenarioOutcome) -> Result<(), TestCaseError> {
    if let Some(violation) = identity_mismatch(
        SOURCE,
        case.scenario_line,
        outcome.scenario_path(),
        outcome.scenario_line(),
    ) {
        prop_assert!(false, "the outcome lost its scenario identity: {violation}");
    }
    Ok(())
}

/// SRC-4: the fold moves the terminal location and the identity onto the failure.
pub(crate) fn check_fold(
    case: &LocatedCase,
    outcome: &ScenarioOutcome,
) -> Result<(), TestCaseError> {
    let Err(failure) = outcome.clone().into_harness_result() else {
        return Ok(());
    };
    if let Some(violation) = location_mismatch(outcome.terminal_source(), failure.step_source()) {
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
    Ok(())
}
