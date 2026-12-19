//! Compile-fail fixture pinning the handwritten binding diagnostic when a
//! parameter's column is absent from one emitting Examples block.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action_occurs() {}

#[then("a result is produced")]
fn result_is_produced() {}

#[scenario(path = "../features/macros/outline_parameter_missing_block.feature")]
fn parameter_missing_from_block(count: String, item: String) {
    let _ = (count, item);
}

fn main() {}
