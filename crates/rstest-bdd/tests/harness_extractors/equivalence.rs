//! Observational equivalence between the extractor and marker spellings.
//!
//! For every context state the wrapper can meet and both access modes, a step
//! taking `Harness`/`HarnessMut` and the same step taking the marker reference
//! must reach the same outcome: both call the step, or both report
//! `StepError::MissingFixture` with the same fixture name and step, differing
//! only in the reported type (the written extractor type versus the inner
//! context type). Each cell also carries its explicit expected outcome, so a
//! row cannot pass by comparing two equally wrong spellings. `MissingFixture`
//! has exactly `name`, `ty`, and `step`, so comparing those three fields is a
//! full-value comparison apart from the documented type difference.

use std::{
    any::Any,
    cell::{Cell, RefCell},
};

use rstest::rstest;
use rstest_bdd::{
    Harness,
    HarnessMut,
    InsertOutcome,
    RSTEST_BDD_HARNESS_CONTEXT_FIXTURE,
    StepContext,
    StepError,
    StepKeyword,
};
use rstest_bdd_macros::when;

use super::{CountingContext, step};

/// The counter the original owned context starts with.
const OWNED_COUNTER: usize = 0;
/// The counter the inserted override starts with.
///
/// Distinct from [`OWNED_COUNTER`] so a probe's read identifies which context
/// the wrapper actually reached.
const OVERRIDE_COUNTER: usize = 7;

thread_local! {
    /// The counter the last shared probe read on this thread.
    static OBSERVED_COUNTER: Cell<Option<usize>> = const { Cell::new(None) };
}

/// A second context type, so a wrong-type state is genuinely different.
#[derive(Debug, Default)]
struct OtherContext;

/// Which spelling a probe step uses.
#[derive(Clone, Copy, Debug)]
enum Spelling {
    /// `Harness<T>` or `HarnessMut<T>`.
    Extractor,
    /// `#[harness_context]` on a reference.
    Marker,
}

/// The access mode a probe asks for.
#[derive(Clone, Copy, Debug)]
enum Mode {
    /// Shared read.
    Shared,
    /// Exclusive write.
    Exclusive,
}

/// One context state from the ADR-0012 storage matrix.
#[derive(Clone, Copy, Debug)]
enum ContextState {
    /// No harness context at all.
    Absent,
    /// An owned context of the requested type.
    Owned,
    /// An owned context of a different type.
    WrongType,
    /// A context inserted by shared reference.
    SharedInserted,
    /// An owned context with an outstanding exclusive guard.
    OutstandingExclusive,
    /// An owned context with an outstanding shared guard.
    OutstandingShared,
    /// An owned context overridden by a step-returned value.
    Override,
}

/// The expected outcome of one cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expected {
    /// The wrapper calls the step.
    Called,
    /// The wrapper reports a missing fixture.
    Missing,
}

/// The observed outcome of invoking a wrapper.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The wrapper called the step.
    Called,
    /// The wrapper reported a missing fixture.
    Missing {
        /// The requested fixture name.
        name: String,
        /// The reported requested type.
        ty: String,
        /// The step function name.
        step: String,
    },
}

impl ContextState {
    /// The outcome this state and mode must produce.
    const fn expected(self, mode: Mode) -> Expected {
        match (self, mode) {
            (Self::Owned | Self::Override, Mode::Shared | Mode::Exclusive)
            | (Self::SharedInserted | Self::OutstandingShared, Mode::Shared) => Expected::Called,
            _ => Expected::Missing,
        }
    }
}

// The two spellings live in sibling modules so both copies of a mode share the
// same function name. The run-time `MissingFixture` names the step by that
// function name, so only then can the equivalence table require the two
// spellings to report the same step as well as the same fixture key.
mod extractor {
    //! Probe steps written with the typed views.

    use super::*;

    #[when("shared extractor probe")]
    pub(super) fn probe(cx: Harness<'_, CountingContext>) {
        OBSERVED_COUNTER.with(|cell| cell.set(Some(cx.counter)));
    }

    #[when("exclusive extractor probe")]
    pub(super) fn probe_exclusive(mut cx: HarnessMut<'_, CountingContext>) { cx.counter += 1; }
}

mod marker {
    //! Probe steps written with the `#[harness_context]` marker.

    use super::*;

    #[when("shared marker probe")]
    pub(super) fn probe(#[harness_context] cx: &CountingContext) {
        OBSERVED_COUNTER.with(|cell| cell.set(Some(cx.counter)));
    }

    #[when("exclusive marker probe")]
    pub(super) fn probe_exclusive(#[harness_context] cx: &mut CountingContext) { cx.counter += 1; }
}

/// The registered probe for one spelling and mode, with its pattern text.
///
/// The wrapper validates the step text against the pattern before it looks
/// up fixtures, so the caller must pass the pattern, not an arbitrary label.
fn probe(spelling: Spelling, mode: Mode) -> (rstest_bdd::StepFn, &'static str) {
    let pattern = match (spelling, mode) {
        (Spelling::Extractor, Mode::Shared) => "shared extractor probe",
        (Spelling::Extractor, Mode::Exclusive) => "exclusive extractor probe",
        (Spelling::Marker, Mode::Shared) => "shared marker probe",
        (Spelling::Marker, Mode::Exclusive) => "exclusive marker probe",
    };
    (step(StepKeyword::When, pattern), pattern)
}

/// Convert a wrapper result into the comparable outcome.
fn outcome(result: Result<rstest_bdd::StepExecution, StepError>) -> Outcome {
    match result {
        Ok(_) => Outcome::Called,
        Err(StepError::MissingFixture { name, ty, step }) => Outcome::Missing { name, ty, step },
        Err(other) => panic!("unexpected step error: {other:?}"),
    }
}

/// Run one cell's probe against a freshly built context.
fn run(state: ContextState, spelling: Spelling, mode: Mode) -> Outcome {
    let owned = StepContext::owned_cell(CountingContext {
        counter: OWNED_COUNTER,
    });
    let other = StepContext::owned_cell(OtherContext);
    let shared = CountingContext {
        counter: OWNED_COUNTER,
    };
    let mut ctx = StepContext::default();
    let mut exclusive_guard = None;
    let mut shared_guard = None;
    match state {
        ContextState::Absent => {}
        ContextState::Owned => {
            ctx.insert_owned_harness_context::<CountingContext>(&owned);
        }
        ContextState::WrongType => {
            ctx.insert_owned_harness_context::<OtherContext>(&other);
        }
        ContextState::SharedInserted => ctx.insert_harness_context(&shared),
        ContextState::OutstandingExclusive => {
            ctx.insert_owned_harness_context::<CountingContext>(&owned);
            exclusive_guard = Some(owned.borrow_mut());
        }
        ContextState::OutstandingShared => {
            ctx.insert_owned_harness_context::<CountingContext>(&owned);
            shared_guard = Some(owned.borrow());
        }
        ContextState::Override => {
            ctx.insert_owned_harness_context::<CountingContext>(&owned);
            let inserted = ctx.insert_value(Box::new(CountingContext {
                counter: OVERRIDE_COUNTER,
            }));
            assert!(
                matches!(inserted, InsertOutcome::Inserted(_)),
                "the override value should insert under the harness key, got {inserted:?}"
            );
        }
    }
    let (step, pattern) = probe(spelling, mode);
    OBSERVED_COUNTER.with(|cell| cell.set(None));
    let result = step(&mut ctx, pattern, None, None);
    drop(exclusive_guard);
    drop(shared_guard);
    if matches!(state, ContextState::Override) {
        verify_override(mode, &owned, &ctx);
    }
    outcome(result)
}

/// The counter held by the context stored under the harness key.
fn harness_counter(ctx: &StepContext<'_>) -> Option<usize> {
    ctx.borrow_harness_context::<CountingContext>()
        .map(|guard| guard.counter)
}

/// Assert the Override cell reaches the inserted value, not the owned cell.
fn verify_override(mode: Mode, owned: &RefCell<Box<dyn Any>>, ctx: &StepContext<'_>) {
    let owned_counter = owned
        .borrow()
        .downcast_ref::<CountingContext>()
        .map(|context| context.counter);
    assert_eq!(
        owned_counter,
        Some(OWNED_COUNTER),
        "the original context must stay untouched"
    );
    let observed = OBSERVED_COUNTER.with(Cell::get);
    let override_counter = harness_counter(ctx);
    match mode {
        Mode::Shared => {
            assert_eq!(
                observed,
                Some(OVERRIDE_COUNTER),
                "the shared probe should read the inserted override"
            );
            assert_eq!(
                override_counter,
                Some(OVERRIDE_COUNTER),
                "an exclusive write must not reach the shared read"
            );
        }
        Mode::Exclusive => {
            assert_eq!(
                override_counter,
                Some(OVERRIDE_COUNTER + 1),
                "the exclusive probe should write the inserted override"
            );
        }
    }
}

#[rstest]
#[case(ContextState::Absent, Mode::Shared)]
#[case(ContextState::Absent, Mode::Exclusive)]
#[case(ContextState::Owned, Mode::Shared)]
#[case(ContextState::Owned, Mode::Exclusive)]
#[case(ContextState::WrongType, Mode::Shared)]
#[case(ContextState::WrongType, Mode::Exclusive)]
#[case(ContextState::SharedInserted, Mode::Shared)]
#[case(ContextState::SharedInserted, Mode::Exclusive)]
#[case(ContextState::OutstandingExclusive, Mode::Shared)]
#[case(ContextState::OutstandingExclusive, Mode::Exclusive)]
#[case(ContextState::OutstandingShared, Mode::Shared)]
#[case(ContextState::OutstandingShared, Mode::Exclusive)]
#[case(ContextState::Override, Mode::Shared)]
#[case(ContextState::Override, Mode::Exclusive)]
fn extractor_and_marker_spellings_agree(#[case] state: ContextState, #[case] mode: Mode) {
    let extractor = run(state, Spelling::Extractor, mode);
    let marker = run(state, Spelling::Marker, mode);
    let expected = state.expected(mode);

    match (&extractor, &marker) {
        (Outcome::Called, Outcome::Called) => assert_eq!(
            expected,
            Expected::Called,
            "both spellings called the step, as {state:?}/{mode:?} expects"
        ),
        (
            Outcome::Missing {
                name: extractor_name,
                ty: extractor_ty,
                step: extractor_step,
            },
            Outcome::Missing {
                name: marker_name,
                ty: marker_ty,
                step: marker_step,
            },
        ) => {
            assert_eq!(
                expected,
                Expected::Missing,
                "both spellings reported a missing fixture for {state:?}/{mode:?}"
            );
            assert_eq!(
                extractor_name, marker_name,
                "both spellings name one fixture key"
            );
            assert_eq!(
                extractor_name, RSTEST_BDD_HARNESS_CONTEXT_FIXTURE,
                "the reported key is the wire-format key"
            );
            assert_eq!(
                extractor_step, marker_step,
                "both spellings report the same step"
            );
            assert_ne!(
                extractor_ty, marker_ty,
                "the written extractor type differs from the marker's inner type"
            );
            assert!(
                extractor_ty.contains("Harness") && extractor_ty.contains("CountingContext"),
                "the extractor reports its written type, got {extractor_ty}"
            );
            assert_eq!(
                marker_ty, "CountingContext",
                "the marker spelling keeps reporting the inner type"
            );
        }
        _ => panic!(
            "the spellings disagree for {state:?}/{mode:?}: extractor {extractor:?}, marker \
             {marker:?}"
        ),
    }
}
