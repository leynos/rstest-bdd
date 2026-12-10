//! Compile-time fixture verifying that a feature-level scenario does not
//! inherit a Rule's tags for `#[scenario]` filtering.
use rstest_bdd_macros::{given, scenario};

#[given("a precondition")]
fn precondition() {}

#[scenario(path = "rule_tag_not_inherited.feature", index = 0, tags = "@rule-tag")]
fn direct_case_must_not_match_rule_tag() {}

const _: &str = include_str!("rule_tag_not_inherited.feature");

fn main() {}