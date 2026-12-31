//! Compile-fail fixture: whitespace inside a placeholder type hint.
//!
//! The shared compiler rejects a hint containing ASCII whitespace; the macro
//! must surface that diagnostic rather than accepting the legacy hint.

use rstest_bdd_macros::given;

#[given("a count {n: u32}")]
fn step(n: u32) {
    let _ = n;
}

fn main() {}
