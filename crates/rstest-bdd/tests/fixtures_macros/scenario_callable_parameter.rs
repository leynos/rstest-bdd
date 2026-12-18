//! Compile-fail fixture: callable emission cannot take a parameter.
use rstest_bdd_macros::scenario;

#[scenario(path = "basic.feature", attributes = [])]
fn callable_parameter(value: u32) {}

fn main() {}
