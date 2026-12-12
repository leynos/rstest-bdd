//! Compile-fail fixture: `skip_unless` may appear only once.

use rstest_bdd_macros::{given, scenario, then, when};

mod gates {
    pub fn first() -> Result<(), String> { Ok(()) }

    pub fn second() -> Result<(), String> { Ok(()) }
}

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(
    path = "basic.feature",
    skip_unless = gates::first,
    skip_unless = gates::second,
)]
fn duplicate_skip_unless() {}

const _: &str = include_str!("basic.feature");

fn main() {}