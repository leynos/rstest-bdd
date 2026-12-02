//! Nightly-only fixture pinning that a generated error silences the boundary.
//!
//! The policy pair below would raise W003, but the tag filter matches no
//! scenario, which is an error for the invocation. A boundary that reports an
//! error emits no warnings, so the snapshot must hold only the no-match error.

use rstest_bdd_macros::{given, scenarios, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

scenarios!(
    "basic.feature",
    tags = "@no-such-tag",
    harness = rstest_bdd_harness_tokio::TokioHarness,
    attributes = rstest_bdd_harness_gpui::GpuiAttributePolicy,
);

compile_error!("nightly suppressed warning snapshot sentinel");

fn main() {}