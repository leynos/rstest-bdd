//! Compile-fail fixture pinning the handwritten no-cases diagnostic for an
//! empty outline that is not the placeholder-free header-only compatibility
//! case.

use rstest_bdd_macros::scenario;

#[scenario(path = "../features/macros/outline_no_rows.feature")]
fn outline_no_rows() {}

fn main() {}
