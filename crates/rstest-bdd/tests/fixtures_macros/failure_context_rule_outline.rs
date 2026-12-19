//! Compile-pass fixture: a rule-owned outline emits a hidden case index,
//! per-row example-pair diagnostics, and the rule name.

#![deny(warnings)]

use rstest_bdd_macros::{given, scenario};

#[given("the value {value} is accepted")]
fn accept_value(value: String) { let _ = value; }

#[scenario(
    path = "failure_context_rule_outline.feature",
    name = "Rule-owned outline compiles"
)]
fn rule_owned_outline(value: String) { let _ = value; }

const _: &str = include_str!("failure_context_rule_outline.feature");

fn main() {}
