//! Compile-pass fixture: a placeholder-free outline with a header-only table.
//!
//! No row survives the table, so the macro must keep the regular single-test
//! shape rather than emit a hidden case index with no `#[case]` to bind it.
//! This is the behaviour `outline_empty_examples.feature` exercises.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action_occurs() {}

#[then("a result is produced")]
fn result_is_produced() {}

#[scenario(path = "../features/macros/outline_empty_examples.feature")]
fn empty_examples() {}

/// Binary entry point required by the trybuild compile-pass fixture.
fn main() {}