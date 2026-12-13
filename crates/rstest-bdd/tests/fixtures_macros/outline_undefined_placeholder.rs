//! Compile-time fixture for literal angle-bracket text in a Scenario Outline.
//!
//! An angle-bracket sequence that does not name a declared Examples column is
//! literal step text, so the scenario compiles and the step matches as written.
use rstest_bdd_macros::{given, scenario};

#[given("step with <undefined>")]
fn step_with_undefined() {}

#[scenario(path = "../features/macros/outline_undefined_placeholder.feature")]
fn undefined_placeholder(valid: &'static str) {}

fn main() {}