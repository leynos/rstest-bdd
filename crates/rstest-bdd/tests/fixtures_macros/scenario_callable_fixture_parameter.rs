//! Compile-fail fixture: callable emission cannot take a fixture parameter.
use rstest_bdd_macros::scenario;

struct World;

#[scenario(path = "basic.feature", attributes = [])]
fn callable_fixture_parameter(#[from(world)] world: World) {}

fn main() {}
