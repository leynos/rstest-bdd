//! Compile-fail fixture for `scenarios!`: a directory whose only outline has
//! no Examples rows must report the unfiltered no-scenarios diagnostic.

use rstest_bdd_macros::scenarios;

scenarios!("scenarios_empty_outline_dir");

fn main() {}
