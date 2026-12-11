//! Compile-fail fixture for the lifecycle transaction boundary: starting one.
//!
//! The folder-replacement boundary has its own fixture. Each holds one error
//! because rustc's parallel frontend does not fix the order in which it
//! reports errors from separate function bodies, so a snapshot of two would
//! compare unequal on some runs.

use rstest_bdd_server::server::lifecycle::WorkspaceLifecycle;

/// Provides the binary entry point and attempts to start a transaction outside
/// the `server` module.
fn main() {
    let mut lifecycle = WorkspaceLifecycle::default();
    lifecycle.begin(Vec::new(), true);
}
