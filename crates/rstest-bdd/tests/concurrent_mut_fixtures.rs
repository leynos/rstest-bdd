//! End-to-end regression test for ADR-0012 guard-based borrowing.
//!
//! A single step takes two `&mut` fixture parameters. Before the redesign
//! this could not compile: `StepContext::borrow_mut` took `&mut self`, so the
//! generated wrapper triggered `E0499` when it held two mutable guards at
//! once. With guard-based interior borrowing the wrapper holds both guards
//! concurrently, and mutation is visible to later steps.

use rstest::fixture;
use rstest_bdd::{StepContext, StepKeyword, assert_step_ok, lookup_step};
use rstest_bdd_macros::{given, scenario, then, when};

/// Counter mutated by steps; one instance per named fixture.
#[derive(Default)]
struct LeftCounter(u32);

/// Second counter type so each fixture has a distinct concrete type.
#[derive(Default)]
struct RightCounter(u32);

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn left() -> LeftCounter { LeftCounter(10) }

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn right() -> RightCounter { RightCounter(20) }

#[given("two counters are available")]
fn counters_available(left: &LeftCounter, right: &RightCounter) {
    assert_eq!(left.0, 10);
    assert_eq!(right.0, 20);
}

#[when("both counters are incremented in one step")]
fn increment_both(left: &mut LeftCounter, right: &mut RightCounter) {
    // Both mutable borrows are alive at the same time inside the generated
    // wrapper — the E0499 case this suite pins.
    left.0 += 1;
    right.0 += 2;
}

#[then("both counters reflect the increments")]
fn counters_reflect_increments(left: &LeftCounter, right: &RightCounter) {
    assert_eq!(left.0, 11);
    assert_eq!(right.0, 22);
}

#[scenario(
    path = "tests/features/concurrent_mut_fixtures.feature",
    name = "One step mutates two fixtures"
)]
fn one_step_mutates_two_fixtures(left: LeftCounter, right: RightCounter) {}

// --- Harness context + world: the GPUI adoption shape ---------------------

use rstest_bdd_harness::{HarnessAdapter, HarnessError, ScenarioRunRequest};

/// Harness-provided context mutated alongside world state.
#[derive(Debug, Default)]
struct CountingContext {
    counter: usize,
}

/// World state mutated in the same step as the harness context.
#[derive(Default)]
struct HarnessWorld {
    entries: Vec<&'static str>,
}

#[derive(Default)]
struct CountingHarness;

impl HarnessAdapter for CountingHarness {
    type Context = CountingContext;

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> Result<T, HarnessError> {
        Ok(request.run(CountingContext::default()))
    }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn harness_world() -> HarnessWorld { HarnessWorld::default() }

#[given("the harness world starts empty")]
fn harness_world_starts_empty(harness_world: &HarnessWorld) {
    assert!(harness_world.entries.is_empty());
}

#[when("the step mutates harness context and world together")]
fn mutate_context_and_world(
    #[from(rstest_bdd_harness_context)] context: &mut CountingContext,
    harness_world: &mut HarnessWorld,
) {
    // Mutable harness context and mutable world state borrowed from the same
    // `StepContext` concurrently — the shape that previously forced GPUI
    // adopters into thread-local workarounds (design doc section 2.7.6.1).
    context.counter += 1;
    harness_world.entries.push("mutated");
}

#[then("the harness context and world reflect the mutations")]
fn context_and_world_reflect_mutations(
    #[from(rstest_bdd_harness_context)] context: &CountingContext,
    harness_world: &HarnessWorld,
) {
    assert_eq!(context.counter, 1);
    assert_eq!(harness_world.entries, ["mutated"]);
}

macro_rules! forwarded_legacy_context_steps {
    ($shared_ty:ty, $mutable_ty:ty) => {
        #[when("a macro-forwarded legacy context is incremented")]
        fn forwarded_mutable_context(#[from(rstest_bdd_harness_context)] context: $mutable_ty) {
            context.counter += 1;
        }

        #[when("a macro-forwarded legacy context is observed")]
        fn forwarded_shared_context(#[from(rstest_bdd_harness_context)] context: $shared_ty) {
            assert_eq!(
                context.counter, 1,
                "the macro-forwarded shared reference should see the increment"
            );
        }
    };
}

forwarded_legacy_context_steps!(&CountingContext, &mut CountingContext);

#[test]
fn macro_forwarded_legacy_references_borrow_the_harness_context() {
    let owned = StepContext::owned_cell(CountingContext::default());
    let mut ctx = StepContext::default();
    ctx.insert_owned_harness_context::<CountingContext>(&owned);
    let mutable_pattern = "a macro-forwarded legacy context is incremented";
    let mutable_step = lookup_step(StepKeyword::When, mutable_pattern.into())
        .expect("the macro-forwarded mutable step should be uniquely registered")
        .expect("the macro-forwarded mutable step should be registered");
    let _ = assert_step_ok!(mutable_step(&mut ctx, mutable_pattern, None, None));
    let shared_pattern = "a macro-forwarded legacy context is observed";
    let shared_step = lookup_step(StepKeyword::When, shared_pattern.into())
        .expect("the macro-forwarded shared step should be uniquely registered")
        .expect("the macro-forwarded shared step should be registered");
    let _ = assert_step_ok!(shared_step(&mut ctx, shared_pattern, None, None));
}

#[scenario(
    path = "tests/features/concurrent_mut_fixtures.feature",
    name = "One step mutates harness context and world",
    harness = CountingHarness,
)]
fn one_step_mutates_harness_context_and_world(harness_world: HarnessWorld) {}
