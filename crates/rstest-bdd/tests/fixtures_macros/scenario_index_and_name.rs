//! Compile-time fixture verifying that `index` and `name` cannot be combined.
use rstest_bdd_macros::scenario;

#[scenario(path = "basic.feature", index = 0, name = "Example scenario")]
fn scenario_with_index_and_name() {}

const _: &str = include_str!("basic.feature");

fn main() {}
