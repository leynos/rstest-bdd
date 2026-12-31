//! Compile-fail fixture: an unmatched closing brace in a step pattern.
//!
//! The macro must report the shared compiler's unmatched-brace message, with
//! its byte position, anchored on the pattern literal.

use rstest_bdd_macros::given;

#[given("broken } step")]
fn step() {}

fn main() {}
