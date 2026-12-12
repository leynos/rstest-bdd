//! Compile-pass fixture: `skip_unless` plus a step that returns a skip.

#![deny(warnings)]

use rstest_bdd::{StepResult, skipped};
use rstest_bdd_macros::{given, scenario, then, when};

mod gates {
    pub fn available() -> Result<(), String> { Ok(()) }
}

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() -> StepResult<()> { skipped("the action is unavailable") }

#[then("a result is produced")]
fn result() {}

#[scenario(path = "basic.feature", skip_unless = gates::available)]
fn skip_unless_pass() {}

const _: &str = include_str!("basic.feature");

fn main() {}