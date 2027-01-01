//! Compile-fail fixture pinning duplicate-header rejection in an emitting
//! handwritten Examples block.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action_occurs() {}

#[then("a result is produced")]
fn result_is_produced() {}

#[scenario(path = "../features/macros/outline_duplicate_headers.feature")]
fn duplicate_headers() {}

fn main() {}
