//! Compile-fail fixture: a duplicate `#[docstring]` marker on one parameter is rejected.

use rstest_bdd_macros::given;

#[given("a step using a duplicate marker")]
fn step(
    #[docstring]
    #[docstring]
    document: rstest_bdd::DocString,
) {
    let _ = document;
}

fn main() {}
