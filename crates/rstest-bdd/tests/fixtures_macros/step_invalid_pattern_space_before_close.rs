//! Compile-fail fixture: whitespace before a placeholder's closing brace.
//!
//! The shared compiler rejects whitespace before `}`; the macro must report
//! that diagnostic at the pattern literal.

use rstest_bdd_macros::given;

#[given("value {n }")]
fn step(n: u32) {
    let _ = n;
}

fn main() {}
