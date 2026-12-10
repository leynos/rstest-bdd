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
//! The predicates and the one-run check live in `sources_checks`; the
//! non-vacuity accumulator and its measured floors live in `sources_witnesses`.
//! The split keeps each module inside the repository's line budget along a
//! seam the two obligations already provide.
//!
//! # Fixed seed and exact floors
//!
//! The case budget is the suite's `CASES` and the seed is fixed, so the
//! classification counts in `sources_witnesses` are deterministic. A class
//! below its floor is a generator defect to fix, not a floor to lower.

use proptest::prelude::*;
use rstest_bdd::runner::{
    FailureKind,
    FailureSite,
    ScenarioOutcome,
    ScenarioStatus,
    StepStatus,
    ValueFate,
};

use super::{
    sequence::located::{
        LocatedCase,
        LocatedStep,
        Shape,
        run_case_located,
        run_case_located_async,
    },
    sources_checks::{check_located, check_sourced},
};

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
