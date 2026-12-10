//! Compile-time fixture asserting the complete effective tag set of a
//! rule-owned scenario, including feature, Rule, and scenario tags.
use rstest_bdd_macros::{given, scenario};

#[given("a precondition")]
fn precondition() {}

#[scenario(path = "rule_tag_not_inherited.feature", name = "Rule case", tags = "@direct-tag")]
fn rule_case_must_not_match_direct_tag() {}

const _: &str = include_str!("rule_tag_not_inherited.feature");

fn main() {}