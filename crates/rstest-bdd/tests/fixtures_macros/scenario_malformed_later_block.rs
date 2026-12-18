//! Compile-fail fixture proving a later Examples block with an oversized row
//! is rejected from raw source spans even though the parser truncates it.

use rstest_bdd_macros::scenario;

#[scenario(path = "../features/macros/outline_malformed_later_block.feature")]
fn malformed_later_block() {}

fn main() {}
