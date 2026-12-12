//! Compile-fail fixture: the unknown-argument message lists `skip_unless`.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(path = "basic.feature", unknown = "value")]
fn unknown_argument() {}

const _: &str = include_str!("basic.feature");

fn main() {}