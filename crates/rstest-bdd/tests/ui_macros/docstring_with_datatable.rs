//! Compile-fail fixture: `#[docstring]` combined with `#[datatable]` is rejected.

use rstest_bdd_macros::given;

#[given("a step using conflicting attributes")]
fn step(
    #[docstring]
    #[datatable]
    document: rstest_bdd::DocString,
) {
    let _ = document;
}

fn main() {}
