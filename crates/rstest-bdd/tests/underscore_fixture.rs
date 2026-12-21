//! End-to-end behaviour tests for underscore-prefixed implicit fixture keys.

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

#[derive(Default)]
struct StreamingState {
    parsed_events: usize,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn world() -> StreamingState { StreamingState::default() }

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn _world() -> &'static str { "explicit _world fixture" }

#[given("the streaming world is available")]
fn world_is_available(world: &mut StreamingState) { world.parsed_events = 1; }

#[when("the parser runs once more")]
fn parser_runs_again(world: &mut StreamingState) { world.parsed_events += 1; }

#[when("the underscore-prefixed streaming world is changed")]
#[expect(
    clippy::used_underscore_binding,
    reason = "the test proves mutable underscore-prefixed fixture injection changes the world"
)]
fn underscore_prefixed_world_is_changed(_world: &mut StreamingState) { _world.parsed_events += 1; }

#[then("implicit underscore fixture lookup uses the world fixture")]
#[expect(
    clippy::used_underscore_binding,
    reason = "the test proves underscore-prefixed implicit fixture injection can be used directly"
)]
fn implicit_lookup_uses_world_fixture(_world: &StreamingState) {
    assert_eq!(_world.parsed_events, 2);
}

#[then("the mutable underscore fixture change is visible")]
fn mutable_underscore_fixture_change_is_visible(world: &StreamingState) {
    assert_eq!(
        world.parsed_events, 3,
        "the mutation through the underscore-prefixed fixture must reach shared state"
    );
}

#[then("explicit from keeps the underscore-prefixed fixture key")]
fn explicit_from_keeps_underscore_fixture_key(#[from(_world)] fixture_name: &'static str) {
    assert_eq!(fixture_name, "explicit _world fixture");
}

macro_rules! forwarded_unsized_referent_step {
    ($referent:ty) => {
        #[then("the forwarded unsized referent step reads the underscore fixture")]
        fn forwarded_unsized_referent(#[from(_world)] fixture_name: &'static $referent) {
            assert_eq!(fixture_name, "explicit _world fixture");
        }
    };
}

forwarded_unsized_referent_step!(str);

#[scenario(path = "tests/features/underscore_fixture.feature")]
fn implicit_underscore_fixture_keys_are_normalized(
    _world: StreamingState,
    #[from(_world)] explicit_fixture_name: &'static str,
) {
    let _ = explicit_fixture_name;
}
