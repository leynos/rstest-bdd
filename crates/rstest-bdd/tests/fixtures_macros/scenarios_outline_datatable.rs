//! Compile-pass fixture: `scenarios!` expands a Scenario Outline whose
//! Background and step carry data tables on stable Rust. The macro shares the
//! `#[scenario]` step-table emitter, so this pins the second entry point.
use rstest_bdd_macros::{given, scenarios, when};

#[given("a background table:")]
fn background_table(datatable: Vec<Vec<String>>) { let _ = datatable; }

#[when("an outline table:")]
fn outline_table(datatable: Vec<Vec<String>>) { let _ = datatable; }

scenarios!("outline_datatable_dir");

// Compile-time guard: fail fast if the feature path changes.
const _: &str = include_str!("outline_datatable_dir/outline_datatable.feature");

fn main() {}
