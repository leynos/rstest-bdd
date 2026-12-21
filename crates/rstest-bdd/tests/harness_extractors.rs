//! Behavioural suite for typed harness-context extractors (roadmap 12.2.1).
//!
//! The steps read and mutate the harness context through `Harness<T>`,
//! `HarnessMut<T>`, and the `#[harness_context]` marker, mutate world state in
//! the same step as an exclusive view, and compare the extractor and marker
//! spellings cell by cell in the `equivalence` module. None of this suite's
//! source spells the reserved fixture key.

#[path = "harness_extractors/equivalence.rs"]
mod equivalence;

use std::cell::Cell;

use rstest::fixture;
use rstest_bdd::{
    Harness,
    HarnessMut,
    RSTEST_BDD_HARNESS_CONTEXT_FIXTURE,
    StepContext,
    StepError,
    StepFixtureRequirements,
    StepKeyword,
    assert_step_err,
    assert_step_ok,
    iter,
    lookup_step,
};
use rstest_bdd_harness::{HarnessAdapter, HarnessError, ScenarioRunRequest};
use rstest_bdd_macros::{given, scenario, then, when};

/// The context a harness adapter supplies to every scenario.
#[derive(Debug, Default)]
pub(crate) struct CountingContext {
    /// How many increments the steps made.
    pub(crate) counter: usize,
}

/// A harness adapter that supplies a fresh [`CountingContext`].
#[derive(Default)]
pub(crate) struct CountingHarness;

impl HarnessAdapter for CountingHarness {
    type Context = CountingContext;

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> Result<T, HarnessError> {
        Ok(request.run(CountingContext::default()))
    }
}

/// World state mutated in the same step as the harness context.
#[derive(Default)]
pub(crate) struct ExtractorWorld {
    /// Values the steps recorded.
    pub(crate) entries: Vec<&'static str>,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn extractor_world() -> ExtractorWorld { ExtractorWorld::default() }

#[given("the harness context starts at zero")]
fn harness_context_starts_at_zero(cx: Harness<'_, CountingContext>) {
    assert_eq!(
        cx.counter, 0,
        "a fresh harness context should start at zero"
    );
}

#[when("a step increments the harness context through HarnessMut")]
fn increment_through_view(mut cx: HarnessMut<'_, CountingContext>) { cx.counter += 1; }

#[then("a step reading through Harness sees one increment")]
fn read_through_harness(cx: Harness<'_, CountingContext>) {
    assert_eq!(cx.counter, 1, "the Harness view should see the increment");
}

#[then("a step reading through the harness_context marker sees one increment")]
fn read_through_marker(#[harness_context] cx: &CountingContext) {
    assert_eq!(
        cx.counter, 1,
        "the marker should reach the same harness context"
    );
}

#[given("the extractor world starts empty")]
fn extractor_world_starts_empty(extractor_world: &ExtractorWorld) {
    assert!(
        extractor_world.entries.is_empty(),
        "the world should start empty"
    );
}

#[when("a step mutates the harness context and the world together")]
fn mutate_context_and_world(
    mut cx: HarnessMut<'_, CountingContext>,
    extractor_world: &mut ExtractorWorld,
) {
    cx.counter += 1;
    extractor_world.entries.push("mutated");
}

#[then("the harness context and the world reflect the mutation")]
fn context_and_world_reflect(cx: Harness<'_, CountingContext>, extractor_world: &ExtractorWorld) {
    assert_eq!(cx.counter, 1, "the context should record the increment");
    assert_eq!(
        extractor_world.entries,
        ["mutated"],
        "the world should record the mutation"
    );
}

#[then("a step reading through two Harness parameters sees the same context")]
fn read_through_two_views(
    first: Harness<'_, CountingContext>,
    second: Harness<'_, CountingContext>,
) {
    assert!(
        std::ptr::eq(std::ptr::from_ref(&*first), std::ptr::from_ref(&*second)),
        "two shared views should reach the same context object"
    );
}

thread_local! {
    /// The counter the last macro-forwarded shared marker step observed.
    static FORWARDED_MARKER_COUNTER: Cell<Option<usize>> = const { Cell::new(None) };
}

macro_rules! forwarded_marker_steps {
    ($shared_ty:ty, $mutable_ty:ty) => {
        #[when("a macro-forwarded marker step increments the harness context")]
        fn forwarded_marker_mutable(#[harness_context] cx: $mutable_ty) { cx.counter += 1; }

        #[when("a macro-forwarded marker step reads the harness context")]
        fn forwarded_marker_shared(#[harness_context] cx: $shared_ty) {
            FORWARDED_MARKER_COUNTER.with(|observed| observed.set(Some(cx.counter)));
        }
    };
}

forwarded_marker_steps!(&CountingContext, &mut CountingContext);

#[given("a step that reads the harness context through Harness")]
fn reads_context_through_harness(cx: Harness<'_, CountingContext>) { let _ = cx.counter; }

#[scenario(
    path = "tests/features/harness_extractors.feature",
    name = "Read and mutate the harness context through extractors",
    harness = CountingHarness,
)]
fn read_and_mutate(extractor_world: ExtractorWorld) {}

#[scenario(
    path = "tests/features/harness_extractors.feature",
    name = "Mutate the harness context and world state in one step",
    harness = CountingHarness,
)]
fn mutate_context_and_world_in_one_step(extractor_world: ExtractorWorld) {}

#[scenario(
    path = "tests/features/harness_extractors.feature",
    name = "Read the harness context twice in one step",
    harness = CountingHarness,
)]
fn read_twice(extractor_world: ExtractorWorld) {}

/// The extractor's step run without a harness must fail at run time with the
/// harness hint, and its requirement must carry the written view type. The
/// attribute pins the current hint text (R7); the companion unit tests pin the
/// typed requirement and the key the message names.
#[scenario(
    path = "tests/features/harness_extractors.feature",
    name = "Request the harness context without a harness"
)]
#[should_panic(expected = "Select a harness-backed scenario")]
fn missing_harness() {}

/// Look up one registered step by keyword and pattern.
pub(crate) fn step(keyword: StepKeyword, pattern: &'static str) -> rstest_bdd::StepFn {
    match lookup_step(keyword, pattern.into()) {
        Ok(Some(step)) => step,
        Ok(None) => panic!("step `{pattern}` is not registered"),
        Err(err) => panic!("step `{pattern}` is ambiguous: {err:?}"),
    }
}

#[test]
fn missing_harness_reports_the_written_extractor_type() {
    let mut ctx = StepContext::default();
    let pattern = "a step that reads the harness context through Harness";
    let reads = step(StepKeyword::Given, pattern);
    // The wrapper validates the text against the pattern before it looks up
    // fixtures, so the invocation must carry the pattern text.
    let err = assert_step_err!(reads(&mut ctx, pattern, None, None));

    match err {
        StepError::MissingFixture { name, ty, .. } => {
            assert_eq!(
                name, RSTEST_BDD_HARNESS_CONTEXT_FIXTURE,
                "the run-time diagnostic still names the wire-format key"
            );
            assert!(
                ty.contains("Harness") && ty.contains("CountingContext"),
                "the wrapper should report the written extractor type, got {ty}"
            );
        }
        other => panic!("expected a missing-fixture error, got {other:?}"),
    }
}

/// A static string fixture for the grouped unsized referent step.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn static_label() -> &'static str { "static label" }

macro_rules! forwarded_unsized_referent_step {
    ($referent:ty) => {
        #[then("a macro-forwarded unsized fixture referent is read")]
        fn forwarded_unsized_referent(#[from(static_label)] label: &'static $referent) {
            assert_eq!(label, "static label");
        }
    };
}

forwarded_unsized_referent_step!(str);

#[test]
fn macro_forwarded_marker_references_borrow_the_context() {
    let owned = StepContext::owned_cell(CountingContext::default());
    let mut ctx = StepContext::default();
    ctx.insert_owned_harness_context::<CountingContext>(&owned);
    let mutable_pattern = "a macro-forwarded marker step increments the harness context";
    let shared_pattern = "a macro-forwarded marker step reads the harness context";

    let _ = assert_step_ok!(step(StepKeyword::When, mutable_pattern)(
        &mut ctx,
        mutable_pattern,
        None,
        None
    ));
    FORWARDED_MARKER_COUNTER.with(|observed| observed.set(None));
    let _ = assert_step_ok!(step(StepKeyword::When, shared_pattern)(
        &mut ctx,
        shared_pattern,
        None,
        None
    ));

    let observed = FORWARDED_MARKER_COUNTER.with(Cell::get);
    assert_eq!(
        observed,
        Some(1),
        "the macro-forwarded shared marker should observe the mutation"
    );
}

#[test]
fn pre_validation_reports_the_written_extractor_type() {
    let pattern = "a step that reads the harness context through Harness";
    let requirements = iter::<StepFixtureRequirements>
        .into_iter()
        .find(|entry| entry.keyword == StepKeyword::Given && entry.pattern.as_str() == pattern)
        .map(|entry| entry.requirements);
    let Some(requirements) = requirements else {
        panic!("the extractor step should publish fixture requirements");
    };
    let requirement = match requirements {
        [requirement] => requirement,
        other => panic!("expected one requirement, got {other:?}"),
    };

    assert_eq!(
        requirement.name, RSTEST_BDD_HARNESS_CONTEXT_FIXTURE,
        "pre-validation names the same key"
    );
    assert!(
        requirement.ty.contains("Harness") && requirement.ty.contains("CountingContext"),
        "pre-validation should report the written type, got {}",
        requirement.ty
    );
}

#[test]
fn macro_forwarded_unsized_referent_step_reads_the_static_label_fixture() {
    let label: &'static str = "static label";
    let mut ctx = StepContext::default();
    ctx.insert("static_label", &label);
    let pattern = "a macro-forwarded unsized fixture referent is read";
    let _ = assert_step_ok!(step(StepKeyword::Then, pattern)(
        &mut ctx, pattern, None, None
    ));
}
