//! Compile-fail fixture: an empty placeholder type hint.
//!
//! The shared compiler rejects an empty hint after the colon; the macro must
//! report that diagnostic at the pattern literal.

use rstest_bdd_macros::given;

#[given("value {n:}")]
fn step(n: u32) {
    let _ = n;
}

fn main() {}
