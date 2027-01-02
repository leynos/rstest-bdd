//! Compile-fail fixture: `#[docstring]` on a placeholder-bound parameter is rejected.

use rstest_bdd_macros::given;

#[given("a step {count}")]
fn step(
    #[docstring]
    count: rstest_bdd::DocString,
) {
    let _ = count;
}

fn main() {}
