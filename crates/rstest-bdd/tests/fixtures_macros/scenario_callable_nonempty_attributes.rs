//! Compile-fail fixture: callable emission accepts only an empty list.
//!
//! A non-empty `attributes = [..]` list names no policy the macro can apply,
//! so parsing must reject it before expansion.
use rstest_bdd_macros::scenario;

#[scenario(
    path = "basic.feature",
    attributes = [rstest_bdd_harness::DefaultAttributePolicy],
)]
fn nonempty_attributes() {}

fn main() {}
