//! The source predicates, the projection, and the one-run check.
//!
//! Split from `sources` to keep every module inside the repository's line
//! budget. This file owns the vocabulary the properties and the corruption
//! controls share: the two mismatch predicates, the [`Projection`] a real run
//! is read through, the driver that runs a property over the located strategy,
//! and [`check_projection`], which composes the individual checks.
//!
//! # Why the checker reads a projection
//!
//! The property's claims are about fields — a record's location, the
//! terminal's, the failure's, the scenario identity, the folded failure — not
//! about an outcome's construction. Reading them into a test-owned projection
//! lets the negative controls corrupt exactly one field of a projection taken
//! from a real run and require the *same composed checker* the property uses to
//! reject it. Calling the predicates directly would prove only that a predicate
//! can fire, not that the property route calls it.
//!
//! # Negative controls
//!
//! `source_controls` corrupts, in turn, the failure's step location, a
//! record's location, a column, and the folded failure's scenario line, and
//! asserts the stage-specific message. Removing the record, terminal, or fold
//! check from [`check_projection`] therefore turns a control red rather than
//! green; the join-key, identity, and exclusivity checks are exercised by the
//! properties, which the corruption controls do not replace.

use std::cell::RefCell;

use proptest::{
    prelude::*,
    test_runner::{Config, RngSeed, TestRunner},
};
use rstest_bdd::runner::{
    FailureSite,
    ScenarioFailure,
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

/// The source fields one run projects, as the checker reads them.
///
/// The fields are owned clones rather than borrows so a control can corrupt
/// one without touching the run it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Projection {
    /// Every record's location, in plan order.
    pub(crate) records: Vec<Option<SourceLocation>>,
    /// The terminal invocation's index, when the run stopped.
    pub(crate) terminal_index: Option<usize>,
    /// The terminal source the outcome reports.
    pub(crate) terminal_source: Option<SourceLocation>,
    /// Whether the outcome stores a skip.
    pub(crate) has_skip: bool,
    /// Whether the outcome stores a failure.
    pub(crate) has_failure: bool,
    /// The skip record's own location, when a skip stopped the run.
    pub(crate) skip_source: Option<SourceLocation>,
    /// The failure's step location, when a failure stopped the run.
    pub(crate) failure_step_source: Option<SourceLocation>,
    /// The failure's site, when a failure stopped the run.
    pub(crate) failure_site: Option<FailureSite>,
    /// The outcome's status.
    pub(crate) status: ScenarioStatus,
    /// The outcome's scenario document.
    pub(crate) scenario_path: String,
    /// The outcome's scenario line, when the plan supplied one.
    pub(crate) scenario_line: Option<u32>,
    /// The folded failure, when the canonical fold returns one.
    pub(crate) folded: Option<FoldedProjection>,
}

/// The source fields of the folded failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoldedProjection {
    /// The failing or skipping invocation's location.
    pub(crate) step_source: Option<SourceLocation>,
    /// The failure's scenario document.
    pub(crate) scenario_path: String,
    /// The failure's scenario line, when the plan supplied one.
    pub(crate) scenario_line: Option<u32>,
}

impl Projection {
    /// Read a real run's source fields into a projection.
    #[must_use]
    pub(crate) fn of(run: &Run) -> Self {
        let outcome = &run.outcome;
        Self {
            records: outcome
                .steps()
                .iter()
                .map(|record| record.source().cloned())
                .collect(),
            terminal_index: run.terminal_index(),
            terminal_source: outcome.terminal_source().cloned(),
            has_skip: outcome.skip().is_some(),
            has_failure: outcome.failure().is_some(),
            skip_source: outcome.skip().and_then(ScenarioSkip::source).cloned(),
            failure_step_source: outcome
                .failure()
                .and_then(ScenarioFailure::step_source)
                .cloned(),
            failure_site: outcome.failure().map(ScenarioFailure::site),
            status: outcome.status(),
            scenario_path: outcome.scenario_path().to_owned(),
            scenario_line: outcome.scenario_line(),
            folded: match outcome.clone().into_harness_result() {
                Ok(()) => None,
                Err(failure) => Some(FoldedProjection {
                    step_source: failure.step_source().cloned(),
                    scenario_path: failure.scenario_path().to_owned(),
                    scenario_line: failure.scenario_line(),
                }),
            },
        }
    }
}

/// Check every source claim one run makes (SRC-1..SRC-5, SRC-9).
pub(crate) fn check_sourced(case: &LocatedCase, run: &Run) -> Result<(), TestCaseError> {
    check_projection(case, &Projection::of(run))
}

/// Check every source claim one projection makes (SRC-1..SRC-5, SRC-9).
pub(crate) fn check_projection(
    case: &LocatedCase,
    projection: &Projection,
) -> Result<(), TestCaseError> {
    let expected = case.expected_locations();
    check_records(projection, &expected)?;
    check_terminal_exclusivity(projection)?;
    if let Some(terminal) = projection.terminal_index {
        check_terminal(projection, &expected, terminal)?;
    }
    check_join_key(projection, &expected)?;
    check_identity(case, projection)?;
    check_fold(case, projection)?;
    Ok(())
}

/// Every record keeps the coordinate its own invocation supplied.
fn check_records(
    projection: &Projection,
    expected: &[Option<SourceLocation>],
) -> Result<(), TestCaseError> {
    for (index, record) in projection.records.iter().enumerate() {
        let supplied = expected.get(index).and_then(Option::as_ref);
        if let Some(violation) = location_mismatch(supplied, record.as_ref()) {
            prop_assert!(false, "record {index} lost its location: {violation}");
        }
    }
    Ok(())
}

/// A stopped run carries exactly one terminal record.
fn check_terminal_exclusivity(projection: &Projection) -> Result<(), TestCaseError> {
    if projection.status != ScenarioStatus::Passed {
        prop_assert!(
            projection.has_skip != projection.has_failure,
            "exactly one of skip and failure must be present when the status is {:?}",
            projection.status,
        );
    }
    Ok(())
}

/// The terminal records agree with each other and with the plan.
fn check_terminal(
    projection: &Projection,
    expected: &[Option<SourceLocation>],
    terminal: usize,
) -> Result<(), TestCaseError> {
    let supplied = expected.get(terminal).and_then(Option::as_ref);
    if let Some(violation) = location_mismatch(supplied, projection.terminal_source.as_ref()) {
        prop_assert!(false, "the terminal source is wrong: {violation}");
    }
    let side = projection
        .skip_source
        .as_ref()
        .or(projection.failure_step_source.as_ref());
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
    projection: &Projection,
    expected: &[Option<SourceLocation>],
) -> Result<(), TestCaseError> {
    let Some(FailureSite::Step(index)) = projection.failure_site else {
        return Ok(());
    };
    let from_table = expected.get(index).and_then(Option::as_ref);
    if let Some(violation) = location_mismatch(from_table, projection.failure_step_source.as_ref())
    {
        prop_assert!(
            false,
            "the failure's index does not join the table: {violation}"
        );
    }
    Ok(())
}

/// Every status carries the plan's scenario identity (SRC-5).
fn check_identity(case: &LocatedCase, projection: &Projection) -> Result<(), TestCaseError> {
    if let Some(violation) = identity_mismatch(
        SOURCE,
        case.scenario_line,
        &projection.scenario_path,
        projection.scenario_line,
    ) {
        prop_assert!(false, "the outcome lost its scenario identity: {violation}");
    }
    Ok(())
}

/// SRC-4: the fold moves the terminal location and the identity onto the failure.
pub(crate) fn check_fold(case: &LocatedCase, projection: &Projection) -> Result<(), TestCaseError> {
    let Some(folded) = projection.folded.as_ref() else {
        return Ok(());
    };
    if let Some(violation) = location_mismatch(
        projection.terminal_source.as_ref(),
        folded.step_source.as_ref(),
    ) {
        prop_assert!(false, "the fold changed the terminal location: {violation}");
    }
    if let Some(violation) = identity_mismatch(
        SOURCE,
        case.scenario_line,
        &folded.scenario_path,
        folded.scenario_line,
    ) {
        prop_assert!(false, "the fold changed the scenario identity: {violation}");
    }
    Ok(())
}
