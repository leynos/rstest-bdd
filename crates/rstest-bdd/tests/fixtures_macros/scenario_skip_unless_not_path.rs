//! Compile-fail fixture: `skip_unless` takes a path, not a string.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(path = "basic.feature", skip_unless = "not a path")]
fn string_skip_unless() {}

const _: &str = include_str!("basic.feature");

fn main() {}