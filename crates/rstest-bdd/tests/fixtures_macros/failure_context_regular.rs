//! Compile-pass fixture: a regular scenario emits the failure-context helper
//! and step sources without a case index or example-pair constant.
//!
//! The fixture denies warnings so the generated failure-context code compiles
//! cleanly in a binary target.

#![deny(warnings)]

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a failure-context precondition")]
fn failure_context_precondition() {}

#[when("the failure-context action runs")]
fn failure_context_action_runs() {}

#[then("a failure-context result is produced")]
fn failure_context_result_is_produced() {}

#[scenario(path = "failure_context_regular.feature")]
fn failure_context_regular() {}

const _: &str = include_str!("failure_context_regular.feature");

fn main() {}
