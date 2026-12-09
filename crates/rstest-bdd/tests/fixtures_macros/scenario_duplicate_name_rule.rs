//! Compile-time fixture verifying that a rule-owned scenario sharing a
//! feature-level title requires an index selector.
use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(path = "duplicate_titles_rule.feature", name = "Shared title")]
fn duplicate_titles_across_rule_ownership() {}

const _: &str = include_str!("duplicate_titles_rule.feature");

fn main() {}