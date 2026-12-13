//! Compile-fail fixture: an Examples row with fewer cells than the header is
//! still rejected. Treating undeclared angle-bracket text as literal must not
//! weaken the diagnostics for a malformed Examples table.
use rstest_bdd_macros::scenario;

#[scenario(path = "../features/macros/outline_missing_column.feature")]
fn missing_column(num: String, text: String) { let _ = (num, text); }

fn main() {}
