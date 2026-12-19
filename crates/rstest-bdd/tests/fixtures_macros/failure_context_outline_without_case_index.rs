//! Compile-pass fixture: an outline with no surviving Examples rows keeps the
//! regular failure-context shape without a hidden case index.

#![deny(warnings)]

use rstest_bdd_macros::{given, scenario};

#[given("a failure-context precondition")]
fn failure_context_precondition() {}

#[scenario(path = "failure_context_outline_without_case_index.feature")]
fn failure_context_outline_without_case_index() {}

const _: &str = include_str!("failure_context_outline_without_case_index.feature");

fn main() {}
