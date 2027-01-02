//! Compile-fail fixture: whitespace before a placeholder type hint's colon.
//!
//! The shared compiler rejects whitespace before the colon; the macro must
//! report that diagnostic at the pattern literal.

use rstest_bdd_macros::given;

#[given("value {n :u32}")]
fn step(n: u32) {
    let _ = n;
}

fn main() {}
