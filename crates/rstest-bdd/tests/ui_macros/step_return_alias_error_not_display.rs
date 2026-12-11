//! Compile-fail fixture for a `Result` alias whose error type lacks `Display`.
//!
//! The direct `Result<_, NotDisplay>` spelling has its own fixture. Each holds
//! one error because rustc's parallel frontend does not fix the order in which
//! it reports independent trait errors, so two errors in one snapshot compare
//! unequal on some runs.

use rstest_bdd_macros::when;

struct NotDisplay;

type Alias<T> = Result<T, NotDisplay>;

#[when("an alias error is not displayable")]
fn alias_error() -> Alias<()> { Err(NotDisplay) }

fn main() {}
