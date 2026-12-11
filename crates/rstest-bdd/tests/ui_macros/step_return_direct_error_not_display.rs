//! Compile-fail fixture for a direct `Result` error type without `Display`.
//!
//! The alias spelling has its own fixture. Each holds one error because
//! rustc's parallel frontend does not fix the order in which it reports
//! independent trait errors, so two errors in one snapshot compare unequal on
//! some runs.

use rstest_bdd_macros::when;

struct NotDisplay;

#[when("a direct error is not displayable")]
fn direct_error() -> Result<(), NotDisplay> { Err(NotDisplay) }

fn main() {}
