//! Compile-fail fixture: a `#[docstring(with = ...)]` decoder must be callable.

use rstest_bdd_macros::given;

const DECODER: usize = 0;

#[given("a step using a non-callable decoder")]
fn step(
    #[docstring(with = DECODER)]
    document: String,
) {
    let _ = document;
}

fn main() {}
