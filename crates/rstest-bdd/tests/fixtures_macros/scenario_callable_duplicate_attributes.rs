//! Compile-fail fixture: `attributes` may appear only once.
use rstest_bdd_macros::scenario;

#[scenario(
    path = "basic.feature",
    attributes = [],
    attributes = rstest_bdd_harness::DefaultAttributePolicy,
)]
fn duplicate_attributes() {}

fn main() {}
