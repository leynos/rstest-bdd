//! Compile-fail fixture: `scenarios!` rejects the callable attribute list.
//!
//! Only `#[scenario]` supports `attributes = []`; the directory macro accepts
//! a policy path only, so the list form must fail at the `attributes` keyword.
use rstest_bdd_macros::scenarios;

scenarios!("tests/features/auto", attributes = []);

fn main() {}
