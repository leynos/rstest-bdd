//! Compile-fail fixture: a `skip_unless` predicate must return a `Result`.

use rstest_bdd_macros::{given, scenario, then, when};

fn available() -> bool { true }

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(path = "basic.feature", skip_unless = available)]
fn wrong_skip_unless_signature() {}

const _: &str = include_str!("basic.feature");

fn main() {}