//! Compile-pass fixture for typed harness-context extractor steps.
//!
//! Covers the documented spellings, the lifetime forms, the admitted patterns,
//! coexistence with world fixtures, the marker path, an asynchronous step, and
//! both `#[from]` opt-outs. A local `Harness` type in a child module proves the
//! opt-out keeps an ordinary fixture of a similar-looking type compiling.

use rstest::fixture;
use rstest_bdd::{Harness, HarnessMut};
use rstest_bdd_harness::{HarnessAdapter, HarnessResult, ScenarioRunRequest};
use rstest_bdd_macros::{given, scenario, then, when};

/// The harness context shared by the scenario's steps.
#[derive(Default)]
pub struct World {
    /// Recorded actions.
    steps: usize,
}

impl World {
    /// Record one action.
    fn record(&mut self) { self.steps += 1; }

    /// How many actions ran.
    const fn steps_run(&self) -> usize { self.steps }
}

/// World state mutated alongside the harness context.
#[derive(Default)]
pub struct UiWorld {
    /// Recorded notes.
    notes: usize,
}

impl UiWorld {
    /// Record one note.
    fn note(&mut self) { self.notes += 1; }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn ui() -> UiWorld { UiWorld::default() }

/// A harness adapter supplying a fresh [`World`].
#[derive(Default)]
pub struct LocalHarness;

impl HarnessAdapter for LocalHarness {
    type Context = World;

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> HarnessResult<T> {
        Ok(request.run(World::default()))
    }
}

pub mod foreign {
    //! A foreign type whose name merely looks like an extractor.

    /// Not an `rstest_bdd` view.
    #[derive(Clone)]
    pub struct Harness<T>(pub T);

    /// Not an `rstest_bdd` mutable view.
    pub struct HarnessMut<T>(pub T);
}

#[given("a precondition")]
fn precondition(cx: Harness<'_, World>) {
    assert_eq!(
        cx.steps_run(),
        0,
        "a fresh harness context should not have run any step"
    );
}

#[when("an action occurs")]
fn action(mut cx: HarnessMut<'_, World>, ui: &mut UiWorld) {
    cx.record();
    ui.note();
}

#[then("a result is produced")]
fn result(first: Harness<'_, World>, second: Harness<'_, World>) {
    assert!(
        std::ptr::eq(&*first, &*second),
        "two shared views should reach the same context"
    );
    assert_eq!(first.steps_run(), 1, "the action should have been recorded");
}

#[when("a qualified exclusive view acts")]
fn qualified(mut cx: rstest_bdd::HarnessMut<'_, World>) { cx.record(); }

#[when("a named lifetime is shared with the world")]
fn named_lifetime<'a>(cx: Harness<'a, World>, ui: &'a UiWorld) {
    let _ = (cx.steps_run(), ui.notes);
}

#[when("the marker spelling still works")]
fn marker(#[harness_context] world: &World) { let _ = world.steps_run(); }

#[when("an asynchronous extractor step runs")]
async fn asynchronous(cx: Harness<'_, World>) {
    let ready = std::future::ready(cx.steps_run()).await;
    let _ = ready;
}

#[when("an extractor is ignored")]
fn ignored(_cx: Harness<'_, World>) {}

#[when("two extractors are ignored")]
fn two_ignored(_: Harness<'_, World>, _: Harness<'_, World>) {}

#[when("an extractor is borrowed by reference pattern")]
fn borrowed(ref cx: Harness<'_, World>) { let _ = cx.steps_run(); }

#[when("a foreign harness type is opted out")]
fn opted_out_named(#[from(harness)] harness: foreign::Harness<u8>) { let _ = harness.0; }

#[when("a foreign harness type is bare opted out")]
fn opted_out_bare(#[from] harness: foreign::Harness<u8>) { let _ = harness.0; }

#[when("a foreign harness type is the marked context behind a reference")]
fn foreign_marker_reference(#[harness_context] cx: &foreign::Harness<u32>) { let _ = cx.0; }

#[when("a foreign harness type is the legacy context behind a reference")]
fn foreign_legacy_reference(#[from(rstest_bdd_harness_context)] cx: &foreign::Harness<u32>) {
    let _ = cx.0;
}

#[when("a foreign harness type is the named context behind a reference")]
fn foreign_named_reference(rstest_bdd_harness_context: &foreign::Harness<u32>) {
    let _ = rstest_bdd_harness_context.0;
}

#[when("a foreign harness type is the underscore-named context behind a reference")]
fn foreign_underscored_named_reference(_rstest_bdd_harness_context: &foreign::Harness<u32>) {
    let _ = _rstest_bdd_harness_context.0;
}

#[when("a foreign harness type is the underscore-named context behind a mutable reference")]
fn foreign_underscored_mutable_reference(_rstest_bdd_harness_context: &mut foreign::Harness<u32>) {
    let _ = _rstest_bdd_harness_context.0;
}

#[when("a foreign mutable harness type is the underscore-named context behind a reference")]
fn foreign_underscored_harness_mut_reference(
    _rstest_bdd_harness_context: &foreign::HarnessMut<u32>,
) {
    let _ = _rstest_bdd_harness_context.0;
}

#[scenario(path = "basic.feature", harness = LocalHarness)]
fn extractor_steps_run(ui: UiWorld) { let _ = ui; }

/// Compile-time guard that fails fast if the feature path changes.
const _: &str = include_str!("basic.feature");

/// Binary entry point required by the trybuild compile-pass fixture.
fn main() {}
