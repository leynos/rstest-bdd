//! File staging utilities for trybuild support.
//!
//! Handles discovery and copying of feature files to the trybuild test
//! environment, ensuring fixtures can locate their dependencies at compile time.

#[path = "staging/alternate_root.rs"]
mod alternate_root;
#[path = "staging/filesystem.rs"]
mod filesystem;
#[path = "staging/fixtures.rs"]
mod fixtures;
#[path = "staging/snapshot_io.rs"]
mod snapshot_io;
#[path = "staging/snapshots.rs"]
mod snapshots;
#[path = "staging/target_root.rs"]
mod target_root;

#[cfg(windows)]
pub(crate) use alternate_root::stage_unrelatable_feature_root;
pub(crate) use fixtures::{macros_fixture, ui_fixture};
pub(super) use snapshots::stage_target_root_snapshots;
pub(crate) use target_root::{effective_target_root, trybuild_target_directory};

#[cfg(test)]
#[path = "staging/tests.rs"]
mod tests;
