//! Compile-fail fixture: callable emission cannot select a scenario outline.
//!
//! The selected feature has an `Examples` table, and callable emission has no
//! test wrapper to supply the hidden case index. The rejection must happen
//! before outline case generation.
use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(
    path = "../features/macros/outline.feature",
    attributes = [],
)]
fn callable_outline() {}

const _: &str = include_str!("../features/macros/outline.feature");

fn main() {}