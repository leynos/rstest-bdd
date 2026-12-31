//! Compile-fail fixture: an unmatched opening brace in a step pattern.
//!
//! The macro must report the shared compiler's unbalanced-brace message at the
//! pattern's byte length.

use rstest_bdd_macros::given;

#[given("broken {")]
fn step() {}

fn main() {}
