//! Hashing the fixture inputs a prepared artefact directory derives from.
//!
//! A preparation stamp must be invalidated when the fixture sources that
//! produced the artefacts change, and only then. A nested build writes its own
//! output inside the tree being hashed, so build output and the stamp itself
//! are excluded: otherwise every preparation would invalidate the fingerprint
//! that describes it, and each run would prepare again.
//!
//! The walk lives in [`walk`], which holds one capability per directory it
//! visits. This module owns the public entry point and the two configuration
//! surfaces a caller can ask about.

use std::{io, path::PathBuf};

mod config;
mod markers;
mod walk;

// Re-exported at the crate's public surface through `preparation`, so this
// cannot be narrower than `pub`: `input_hash` exists to hash what a caller
// names, and discovering Cargo's own configuration is part of that list.
//
// `cargo_config_inputs_from_with` is reached through `preparation` only by
// `macrotest_support`, itself gated behind `test-support`, so this re-export
// carries the same gate rather than pulling the helper into every build.
// `effective_cargo_configs_from_with` stays unconditional: the preparation
// probe's toolchain selection uses it on every build.
#[cfg(feature = "test-support")]
pub(crate) use config::cargo_config_inputs_from_with;
// The narrow seam the configuration cases vary instead of the process's
// environment. It is reached only from `#[cfg(test)]` modules, so a release
// build does not carry it.
#[cfg(test)]
pub(crate) use config::cargo_config_inputs_with;
pub(crate) use config::effective_cargo_configs_from_with;
// The toolchain resolver re-roots a relative `CARGO_HOME` for the child it is
// identifying, and must use the same rule as the configuration walk.
pub(crate) use config::resolve_cargo_home;
pub use config::{cargo_config_inputs, cargo_config_inputs_from};
// The sorted-walk seam its cases drive directly. It has no production caller
// outside the walk, so a release build does not carry the re-export.
#[cfg(test)]
pub(super) use walk::{Walk, hash_names, hash_sorted};

/// Hash the inputs a preparation family's artefacts derive from.
///
/// `roots` may name files or directories; directories are walked in sorted
/// order and every regular file contributes its relative path, length and
/// bytes. A symbolic link contributes its own name and, through the link, the
/// contents of its target, because that is what Cargo reads. Directory entries
/// named `target`, `.git` or `wip` are skipped, as are the stamp files the
/// preparation module writes and the `.profraw` profiles an instrumented test
/// binary leaves behind, so a nested build never invalidates the fingerprint
/// that describes it. A directory carrying Cargo's `CACHEDIR.TAG` signature is
/// skipped too, because Cargo writes that tag into whichever target directory
/// the build resolved — the basename rule cannot recognize a custom
/// `CARGO_TARGET_DIR` or `build.target-dir`.
///
/// Each entry contributes what kind of entry it is, and each directory
/// contributes `DIRECTORY_END` after its last entry, so the walk records the
/// shape of the tree and not only the sequence of names in it. Without those
/// markers, moving `tests/check.rs` to `src/tests/check.rs` beside an unchanged
/// `src/lib.rs` produces the same stream of names and contents — `src`,
/// `lib.rs`, `tests`, `check.rs` — and the stamp would survive a move that
/// changes which files the fixture compiles.
///
/// `wip` is excluded because `trybuild` writes its scratch directory there,
/// beside the crate under test rather than inside the target directory. The
/// preparation computes this hash before it runs the build that creates that
/// directory, so counting it would make every stamp stale the moment it was
/// written.
///
/// Following a link means the walk can be led back to a directory it is
/// already inside; the walk cuts the descent there, so a cyclic tree is hashed
/// rather than walked for ever.
///
/// # Parameters
/// - `roots`: The files and directories the preparation's artefacts derive from, in the order the
///   caller wants them hashed.
///
/// # Returns
/// The sixteen-digit hexadecimal digest of every entry beneath `roots`. It is
/// stable across processes and platforms: nothing platform-specific — a
/// resolved path, a separator or a `read_dir` order — reaches the hasher.
///
/// # Errors
///
/// Returns the read error when a named input or one of its files cannot be
/// read.
pub fn input_hash(roots: &[PathBuf]) -> io::Result<String> { walk::hash_roots(roots) }

// The unit tests live beside this file so the walk they exercise keeps its own
// file under the repository's line budget.
#[cfg(test)]
#[path = "input_hash/tests.rs"]
mod tests;

// The cache-directory tag cases sit apart from the walk's own unit tests so
// each file stays inside the repository's line budget.
#[cfg(test)]
#[path = "input_hash/cache_tests.rs"]
mod cache_tests;

// Symbolic links are only created by these cases on Unix; the Windows lanes
// compile with `-D warnings`, so an empty Unix-only module would leave its
// imports unused there.
#[cfg(all(test, unix))]
#[path = "input_hash/link_tests.rs"]
mod link_tests;

// The parent-capability race cases construct Unix symbolic links and a
// replacement spelling, so they are Unix-only for the same reason.
#[cfg(all(test, unix))]
#[path = "input_hash/parent_tests.rs"]
mod parent_tests;

// The directory-open race cases construct Unix symbolic links and replace a
// classified directory in the walk's open window, so they are Unix-only too.
#[cfg(all(test, unix))]
#[path = "input_hash/walk_open_tests.rs"]
mod walk_open_tests;

// Windows root-relative link chains and the dotted file root are only
// constructible on Windows, so their baseline comparisons live here.
#[cfg(all(test, windows))]
#[path = "input_hash/windows_link_tests.rs"]
mod windows_link_tests;
