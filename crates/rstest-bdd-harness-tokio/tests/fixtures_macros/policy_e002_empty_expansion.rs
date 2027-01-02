//! Compile-fail fixture: the alias plus a harness over a feature with no
//! scenarios.
//!
//! `scenarios!` generates no test here, so E002 must not fire. The expected
//! snapshot contains only the empty-expansion diagnostic; an E002 finding
//! would add a second error and fail the snapshot.

use rstest_bdd_macros::{given, scenarios, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

scenarios!(
    "empty_policy_e002.feature",
    runtime = "tokio-current-thread",
    harness = rstest_bdd_harness_tokio::TokioHarness,
);

fn main() {}
