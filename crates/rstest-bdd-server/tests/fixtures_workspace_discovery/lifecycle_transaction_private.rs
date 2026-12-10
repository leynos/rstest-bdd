//! Compile-fail fixture for the lifecycle transaction boundary.

use rstest_bdd_server::server::lifecycle::WorkspaceLifecycle;

/// Attempts to start a transaction outside the `server` module.
fn start_outside_server(lifecycle: &mut WorkspaceLifecycle) {
    lifecycle.begin(Vec::new(), true);
}

/// Attempts to replace folders outside the `server` module.
fn set_folders_outside_server(lifecycle: &mut WorkspaceLifecycle) {
    lifecycle.set_folders(Vec::new());
}

/// Provides the binary entry point required by the compile-fail fixture.
fn main() {
    let mut lifecycle = WorkspaceLifecycle::default();
    start_outside_server(&mut lifecycle);
    set_folders_outside_server(&mut lifecycle);
}