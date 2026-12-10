//! The location dimension for generated plans, and the plans it builds.
//!
//! The existing `generator::case` draws a plan and an arrangement and knows
//! nothing about source coordinates; `run::plan_for` gives every invocation
//! its one-based line and no column. This module adds the dimensions the
//! source-identity properties need — a per-step coordinate shape, an optional
//! scenario line, and both halves of the skip policy — without changing the
//! existing strategy or its consumers.
//!
//! # Why a sibling strategy rather than a field on [`Step`](super::Step)
//!
//! `Step` is read by every property, control, and failure message in the
//! suite. Adding a field would touch all of them for a dimension only the new
//! properties use, and it would make the existing suite's coverage depend on a
//! shape it never reads. A separate strategy over the same [`Kind`] vocabulary
//! keeps each suite's domain explicit and lets the source properties draw the
//! skip policy they need without changing the sequence suite's.
//!
//! # Distinct coordinates
//!
//! Lines are `100 + 10 * index` and columns `3 + index`, so a record that
//! copied a neighbour's coordinate, the scenario's line, or a renumbered value
//! disagrees with every expectation. The boundary values (`1`, `u32::MAX`) are
//! covered by the executed-run table instead, so neighbouring steps here never
//! collide.

use std::{
    any::Any,
    cell::RefCell,
    task::{Context, Poll, Waker},
};

use proptest::prelude::*;
use rstest_bdd::{
    StepContext,
    runner::{
        ScenarioOutcome,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        SourceLocation,
        StepInvocation,
        run_scenario,
        run_scenario_async,
    },
};

use super::{Arrangement, Run, SENTINEL, Step, context_for, executed, observed, reset_logs};

/// The document every generated plan claims.
pub(crate) const SOURCE: &str = "notes/located-sequence.md";

/// The line a generated plan records for its scenario declaration, when it has
/// one.
///
/// Far above every step line, so a plan-side value copied into a step record —
/// or the reverse — fails rather than coinciding.
pub(crate) const SCENARIO_LINE: u32 = 41;

/// How much of a step's coordinate a generated plan supplies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// No coordinate at all.
    Absent,
    /// A path and a line.
    Line,
    /// A path, a line, and a column.
    LineAndColumn,
}

impl Shape {
    /// Every shape, for the strategy.
    pub(crate) const ALL: [Self; 3] = [Self::Absent, Self::Line, Self::LineAndColumn];

    /// The location this shape supplies for the step at `index`.
    #[must_use]
    pub(crate) fn location(self, index: usize) -> Option<SourceLocation> {
        let line = line(index);
        match self {
            Self::Absent => None,
            Self::Line => Some(SourceLocation::new_static(SOURCE, line, None)),
            Self::LineAndColumn => Some(SourceLocation::new_static(
                SOURCE,
                line,
                Some(column(index)),
            )),
        }
    }
}

/// One generated invocation with its coordinate shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocatedStep {
    /// Which registered step answers it.
    pub(crate) step: Step,
    /// How much coordinate the plan supplies for it.
    pub(crate) shape: Shape,
}

/// One generated case: a plan, its context, and the policy it runs under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocatedCase {
    /// The invocations, in plan order.
    pub(crate) steps: Vec<LocatedStep>,
    /// What the context is built with.
    pub(crate) arrangement: Arrangement,
    /// The scenario's declared line, when the plan records one.
    pub(crate) scenario_line: Option<u32>,
    /// Whether the plan itself permits skipping.
    pub(crate) allow_skipped: bool,
    /// The `fail_on_skipped` the scope injects.
    pub(crate) fail_on_skipped: bool,
}

impl LocatedCase {
    /// The location the step at `index` was built with.
    #[must_use]
    pub(crate) fn expected_location(&self, index: usize) -> Option<SourceLocation> {
        self.steps
            .get(index)
            .and_then(|located| located.shape.location(index))
    }

    /// Every step's expected location, in plan order.
    #[must_use]
    pub(crate) fn expected_locations(&self) -> Vec<Option<SourceLocation>> {
        (0..self.steps.len())
            .map(|index| self.expected_location(index))
            .collect()
    }
}

/// A strategy drawing a located case over the existing sequence domain.
///
/// The base plan and arrangement come from `generator::case`, so the source
/// properties run over the same nine step kinds and crafted shapes as the
/// sequence properties. The coordinate shapes are drawn once the plan's length
/// is known, one per invocation, and the three policy dimensions are drawn
/// independently so every combination is reachable.
pub(crate) fn located_case() -> impl Strategy<Value = LocatedCase> {
    (
        super::case(),
        prop::bool::ANY,
        prop::bool::ANY,
        prop::bool::ANY,
    )
        .prop_flat_map(
            |((steps, arrangement), has_line, allow_skipped, fail_on_skipped)| {
                let count = steps.len();
                (
                    prop::collection::vec(
                        prop::sample::select(Shape::ALL.as_slice()),
                        count..=count,
                    ),
                    Just((steps, arrangement, has_line, allow_skipped, fail_on_skipped)),
                )
            },
        )
        .prop_map(
            |(shapes, (steps, arrangement, has_line, allow_skipped, fail_on_skipped))| {
                let located = steps
                    .into_iter()
                    .zip(shapes)
                    .map(|(step, shape)| LocatedStep { step, shape })
                    .collect();
                LocatedCase {
                    steps: located,
                    arrangement,
                    scenario_line: has_line.then_some(SCENARIO_LINE),
                    allow_skipped,
                    fail_on_skipped,
                }
            },
        )
}

/// The plan a located case describes.
#[must_use]
pub(crate) fn plan_for_located(case: &LocatedCase) -> ScenarioPlan {
    let mut builder =
        ScenarioPlanBuilder::new("Located sequence", SOURCE).allow_skipped(case.allow_skipped);
    if let Some(line) = case.scenario_line {
        builder = builder.at_line(line);
    }
    for (index, located) in case.steps.iter().enumerate() {
        let invocation = StepInvocation::new(located.step.keyword, located.step.kind.text(index));
        builder = builder.step(at_shape(invocation, located.shape, index));
    }
    builder.build()
}

/// Attach the shape's coordinate to an invocation.
fn at_shape(invocation: StepInvocation, shape: Shape, index: usize) -> StepInvocation {
    match shape.location(index) {
        Some(location) => invocation.at(location),
        None => invocation,
    }
}

/// Run one located case synchronously and collect what the properties read.
pub(crate) fn run_case_located(case: &LocatedCase) -> Run {
    reset_logs();
    let plan = plan_for_located(case);
    let cells = probe_cells(case.arrangement);
    let mut ctx = context_for(case.arrangement, &cells);
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(case.fail_on_skipped);
    let outcome = run_scenario(&plan, scope);
    Run {
        outcome,
        executed: executed(),
        readings: observed(),
    }
}

/// Run one located case asynchronously and collect what the properties read.
///
/// The polls are driven by hand for the reason `sequence/run.rs` gives: every
/// generated step completes on its first poll, so the bound turns a step that
/// parked into a failure rather than a hang.
pub(crate) fn run_case_located_async(case: &LocatedCase) -> Run {
    reset_logs();
    let plan = plan_for_located(case);
    let cells = probe_cells(case.arrangement);
    let mut ctx = context_for(case.arrangement, &cells);
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(case.fail_on_skipped);

    let mut run = Box::pin(run_scenario_async(&plan, scope));
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let resolved = (1..=MAX_POLLS).find_map(|_| match run.as_mut().poll(&mut cx) {
        Poll::Ready(outcome) => Some(outcome),
        Poll::Pending => None,
    });
    let Some(outcome) = resolved else {
        panic!(
            "the asynchronous runner stayed pending for {MAX_POLLS} polls on a plan whose steps all resolve without parking, so it is not the runner this property is about"
        );
    };
    Run {
        outcome,
        executed: executed(),
        readings: observed(),
    }
}

/// The most times a generated plan may be polled before the async leg gives up.
///
/// Mirrors `sequence/run.rs`'s bound, for the same reason: every kind this
/// suite registers resolves without parking, so exceeding it means the
/// property's subject changed.
const MAX_POLLS: usize = 64;

/// The probe fixture cells an arrangement describes.
///
/// `sequence/run.rs` keeps its copy private; this file builds the same shape so
/// a located case's context cannot differ from an unlocated one's.
fn probe_cells(arrangement: Arrangement) -> Vec<RefCell<Box<dyn Any>>> {
    (0..arrangement.probes())
        .map(|_| StepContext::owned_cell(super::steps::Probe(SENTINEL)))
        .collect()
}

/// The one-based line a shape supplies for the step at `index`.
fn line(index: usize) -> u32 { 100 + 10 * u32::try_from(index).unwrap_or(0) }

/// The one-based column a shape supplies for the step at `index`.
fn column(index: usize) -> u32 { 3 + u32::try_from(index).unwrap_or(0) }

/// The terminal status of a run, as the source witness classifies it.
#[must_use]
pub(crate) fn terminal_class(outcome: &ScenarioOutcome) -> TerminalClass {
    match outcome.status() {
        rstest_bdd::runner::ScenarioStatus::Passed => TerminalClass::None,
        rstest_bdd::runner::ScenarioStatus::Skipped => TerminalClass::Skip,
        _ => match outcome
            .failure()
            .and_then(|failure| failure.error().map(rstest_bdd::runner::FailureKind::of))
        {
            Some(rstest_bdd::runner::FailureKind::Assertion) => TerminalClass::HandlerError,
            Some(rstest_bdd::runner::FailureKind::Undefined) => TerminalClass::Undefined,
            Some(rstest_bdd::runner::FailureKind::MissingFixture) => TerminalClass::MissingFixture,
            Some(rstest_bdd::runner::FailureKind::Panic) => TerminalClass::Panic,
            _ => TerminalClass::Other,
        },
    }
}

/// The classes of terminal a located case can end with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TerminalClass {
    /// The plan ran to its end without a terminal event.
    None,
    /// A skip ended the run.
    Skip,
    /// A handler returned an error.
    HandlerError,
    /// A step resolved to no definition.
    Undefined,
    /// A step required a fixture the context lacked.
    MissingFixture,
    /// A step's handler panicked.
    Panic,
    /// A classification this suite does not expect from its generator.
    Other,
}
