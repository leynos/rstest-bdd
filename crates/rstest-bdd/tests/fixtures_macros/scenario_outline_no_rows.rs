//! Compile-fail fixture: an outline whose Examples blocks emit no cases.
//!
//! Both declared blocks are empty (one header-only and one tableless), so no
//! case can be generated. The diagnostic must name the scenario rather than
//! leaving `rstest` to report a missing case argument.

use rstest_bdd_macros::{given, scenario};

#[given("a precondition")]
fn precondition() {}

#[scenario(path = "../features/macros/outline_no_rows.feature")]
fn outline_without_rows(num: String) {}

fn main() {}