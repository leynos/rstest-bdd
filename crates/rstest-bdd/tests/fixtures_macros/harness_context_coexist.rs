//! Compile-pass fixture proving `#[harness_context]` and the legacy
//! `#[from(rstest_bdd_harness_context)]` spelling coexist in one suite.
//!
//! The foreign lookalike steps keep the legacy reserved-key meaning for
//! reference types (D35) and for an owned type behind a non-extractor-shaped
//! alias (D40). This known legacy fixture is the only reserved-key fixture that
//! spells the lookalike forms, keeping the extractor fixture free of them.

use rstest_bdd_harness::{
    AttributePolicy, HarnessAdapter, HarnessResult, ScenarioRunRequest, TestAttribute,
};
use rstest_bdd_macros::{given, scenario, then, when};

/// Minimal world stand-in so the compile contract exercises a typed harness
/// context without adding a framework dependency.
#[derive(Default)]
pub struct World {
    steps: usize,
}

impl World {
    /// Records one executed step for the coexistence assertions.
    fn record_step(&mut self) {
        self.steps += 1;
    }

    /// How many steps have run so far.
    const fn steps_run(&self) -> usize {
        self.steps
    }
}

/// Public harness type shaped like a first-party adapter export.
#[derive(Default)]
pub struct LocalHarness;

/// Harness adapter that supplies a fresh `World` to every scenario.
impl HarnessAdapter for LocalHarness {
    /// Scenario context type shared by the step functions.
    type Context = World;

    /// Runs a scenario request with a fresh empty `World`.
    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> HarnessResult<T> {
        Ok(request.run(World::default()))
    }
}

/// Public attribute policy type shaped like a first-party adapter export.
pub struct LocalAttributePolicy;

/// Attributes returned by the policy implementation.
const LOCAL_TEST_ATTRIBUTES: [TestAttribute; 1] = [TestAttribute::new("rstest::rstest")];

/// Attribute policy implementation used by the scenario macro.
impl AttributePolicy for LocalAttributePolicy {
    /// Returns the test attributes applied to generated tests.
    fn test_attributes() -> &'static [TestAttribute] {
        &LOCAL_TEST_ATTRIBUTES
    }
}

/// A precondition reached through the readable marker.
#[given("a precondition")]
fn precondition(#[harness_context] world: &World) {
    assert_eq!(world.steps_run(), 0);
}

/// An action reached through the legacy `#[from(...)]` spelling.
#[when("an action occurs")]
fn action(#[from(rstest_bdd_harness_context)] world: &mut World) {
    world.record_step();
}

/// A result reached through the readable marker again.
#[then("a result is produced")]
fn result(#[harness_context] world: &World) {
    assert_eq!(world.steps_run(), 1);
}

/// Compile-checked scenario using the local harness and policy.
#[scenario(
    path = "basic.feature",
    harness = LocalHarness,
    attributes = LocalAttributePolicy,
)]
fn marker_and_legacy_spelling_coexist() {}

pub mod foreign {
    //! A foreign type whose name merely looks like an extractor.

    /// Not an `rstest_bdd` view.
    #[derive(Clone)]
    pub struct Harness<T>(pub T);

    /// Not an `rstest_bdd` mutable view.
    pub struct HarnessMut<T>(pub T);
}

/// An alias whose final segment is not extractor-shaped.
type AliasedForeignHarness = foreign::Harness<u32>;

/// A foreign lookalike behind the legacy `#[from(...)]` spelling and a reference.
#[when("a foreign harness type is the legacy context behind a reference")]
fn foreign_legacy_reference(#[from(rstest_bdd_harness_context)] cx: &foreign::Harness<u32>) {
    let _ = cx.0;
}

/// A foreign lookalike behind the reserved parameter name and a reference.
#[when("a foreign harness type is the named context behind a reference")]
fn foreign_named_reference(rstest_bdd_harness_context: &foreign::Harness<u32>) {
    let _ = rstest_bdd_harness_context.0;
}

/// An ignored foreign lookalike reached through the reserved parameter name.
#[when("a foreign harness type is the underscore-named context behind a reference")]
fn foreign_underscored_named_reference(_rstest_bdd_harness_context: &foreign::Harness<u32>) {
    let _ = _rstest_bdd_harness_context.0;
}

/// A mutable foreign lookalike reached through the reserved parameter name.
#[when("a foreign harness type is the underscore-named context behind a mutable reference")]
fn foreign_underscored_mutable_reference(_rstest_bdd_harness_context: &mut foreign::Harness<u32>) {
    let _ = _rstest_bdd_harness_context.0;
}

/// A foreign mutable lookalike reached through the reserved parameter name.
#[when("a foreign mutable harness type is the underscore-named context behind a reference")]
fn foreign_underscored_harness_mut_reference(
    _rstest_bdd_harness_context: &foreign::HarnessMut<u32>,
) {
    let _ = _rstest_bdd_harness_context.0;
}

/// The D40 alias migration for an owned foreign lookalike with the legacy
/// reserved-key spelling.
#[when("a foreign harness type is the legacy context through an alias")]
fn foreign_owned_alias_legacy(#[from(rstest_bdd_harness_context)] cx: AliasedForeignHarness) {
    let _ = cx.0;
}

macro_rules! forwarded_reserved_key_steps {
    (
        $marker_shared:ty,
        $marker_mutable:ty,
        $legacy_shared:ty,
        $legacy_mutable:ty,
        $named_shared:ty,
        $named_mutable:ty
    ) => {
        #[when("a macro-forwarded marker context is read")]
        fn forwarded_marker_shared(#[harness_context] world: $marker_shared) {
            let _ = world.steps_run();
        }

        #[when("a macro-forwarded marker context is mutated")]
        fn forwarded_marker_mutable(#[harness_context] world: $marker_mutable) {
            world.record_step();
        }

        #[when("a macro-forwarded legacy context is read")]
        fn forwarded_legacy_shared(
            #[from(rstest_bdd_harness_context)] world: $legacy_shared,
        ) {
            let _ = world.steps_run();
        }

        #[when("a macro-forwarded legacy context is mutated")]
        fn forwarded_legacy_mutable(
            #[from(rstest_bdd_harness_context)] world: $legacy_mutable,
        ) {
            world.record_step();
        }

        #[when("a macro-forwarded named context is read")]
        fn forwarded_named_shared(rstest_bdd_harness_context: $named_shared) {
            let _ = rstest_bdd_harness_context.steps_run();
        }

        #[when("a macro-forwarded named context is mutated")]
        fn forwarded_named_mutable(rstest_bdd_harness_context: $named_mutable) {
            rstest_bdd_harness_context.record_step();
        }
    };
}

forwarded_reserved_key_steps!(
    &World,
    &mut World,
    &World,
    &mut World,
    &World,
    &mut World
);

/// Compile-time guard that fails fast if the feature path changes.
const _: &str = include_str!("basic.feature");

/// Binary entry point required by the trybuild compile-pass fixture.
fn main() {}
