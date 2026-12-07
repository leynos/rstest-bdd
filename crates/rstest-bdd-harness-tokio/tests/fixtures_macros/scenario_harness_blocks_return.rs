//! Compile-pass fixture: harness-driven scenarios accept an infallible block
//! that uses `return` and a fallible `Result` block, under both a first-party
//! Tokio harness and the standard harness.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

/// Error type used by the fallible scenario blocks.
#[derive(Debug)]
struct ScenarioFailure;

/// A fallible helper the generated block reaches through `?`.
fn may_fail() -> Result<(), ScenarioFailure> { Ok(()) }

#[scenario(
    path = "basic.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn infallible_return_under_the_tokio_harness() { return; }

#[scenario(path = "basic.feature", harness = rstest_bdd_harness::StdHarness)]
fn infallible_return_under_the_standard_harness() { return; }

#[scenario(
    path = "basic.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn fallible_result_under_the_tokio_harness() -> Result<(), ScenarioFailure> {
    may_fail()?;
    Ok(())
}

#[scenario(path = "basic.feature", harness = rstest_bdd_harness::StdHarness)]
fn fallible_result_under_the_standard_harness() -> Result<(), ScenarioFailure> {
    may_fail()?;
    Ok(())
}

const _: &str = include_str!("basic.feature");

fn main() {}