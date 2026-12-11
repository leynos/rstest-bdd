//! Shared helpers for harness crates that run `macrotest` and `trybuild`
//! against fixture crates.
//!
//! These utilities back the `macro_compile` integration suites in the Tokio
//! and GPUI harness crates so both can resolve `cargo expand`, decide whether
//! macrotest refresh is enabled, perform substring assertions over
//! `.expanded.rs` snapshot files, and prepare the trybuild build tree their
//! compile-time cases run in without re-implementing identical code in each
//! crate. The module is exposed as a hidden API for those harness tests only
//! and is not part of the supported public surface.
//!
//! Snapshot paths are passed as absolute paths because each caller's
//! `CARGO_MANIFEST_DIR` resolves at compile time inside the caller crate;
//! sharing the helpers via this module avoids that per-crate coupling.

use std::{
    error::Error,
    io,
    path::{Path, PathBuf},
};

mod cargo_query;
mod snapshots;
mod tree;

use cargo_query::metadata_command;
pub use snapshots::{assert_snapshot_contains, assert_snapshot_omits, snapshot_refresh_is_enabled};
pub use tree::TrybuildTree;

/// Computes the Cargo target root trybuild builds its generated crates into.
///
/// `trybuild` asks `cargo metadata` for the target directory and then sets
/// `CARGO_TARGET_DIR` to `<target>/tests/trybuild` for every generated crate.
/// That directory, not the workspace `target`, is the artefact directory a
/// preparation has to warm and stamp.
///
/// Resolution goes through `cargo metadata` so the preparation and the timed
/// cases describe the same tree: metadata reads `CARGO_TARGET_DIR` from the
/// environment, so a coverage driver that exports it is followed, while an
/// outer `--target-dir` flag is invisible to both and therefore still leaves
/// them in step with each other.
///
/// # Errors
///
/// Returns the `cargo metadata` error when the manifest cannot be resolved.
pub fn trybuild_target_root(manifest_path: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let metadata = metadata_command(manifest_path).exec()?;
    Ok(metadata
        .target_directory
        .into_std_path_buf()
        .join("tests/trybuild"))
}

/// Computes the trybuild scratch directory for the crate whose manifest lives
/// at `manifest_path`.
///
/// The returned path joins the shared trybuild root with `target_subdir`,
/// matching the layout trybuild uses for per-crate scratch space.
///
/// # Errors
///
/// As [`trybuild_target_root`].
pub fn trybuild_crate_root(
    manifest_path: &Path,
    target_subdir: &str,
) -> Result<PathBuf, Box<dyn Error>> {
    Ok(trybuild_target_root(manifest_path)?.join(target_subdir))
}

/// Refuse a preparation run that carries a `trybuild=` fixture filter.
///
/// Callers that prepare a trybuild tree through [`TrybuildTree`] get this for
/// free; a caller that drives `nested_cargo::prepare_now` directly must call it
/// itself, because a filter is visible only to the process's arguments and not
/// to the preparation state.
///
/// `trybuild` reads filters from the test binary's own arguments — `cargo test
/// -- name trybuild=<substring>` — and retains only the queued fixtures whose
/// path contains the substring. A preparation that ran with one would queue two
/// probes, have one or both dropped, and still write the complete stamp for the
/// whole family: the stamp would then vouch for artefacts that the narrowed run
/// never compiled. The gate would admit the timed case into a partially cold
/// tree, which is exactly the failure the preparation exists to prevent.
///
/// Refusing is the safe half of the choice. The alternative — silently dropping
/// the filter — would make a deliberately narrow invocation compile the full
/// graph, which is the expense a developer using the filter was avoiding. A
/// filtered *assertion* over an already-prepared tree is unaffected: it does not
/// reach this function, because the gate accepts the stamp and returns before
/// preparing.
///
/// The argument list is read with [`std::env::args_os`], the same source
/// `trybuild` uses, so this guard cannot disagree with the library about what a
/// filter is.
///
/// # Errors
///
/// Returns a [`io::ErrorKind::InvalidInput`] error naming the offending filter
/// when any argument starts with `trybuild=` and has a non-empty suffix.
pub fn reject_trybuild_filter() -> io::Result<()> {
    trybuild_filter(std::env::args_os().filter_map(|argument| argument.into_string().ok()))
}

/// The decision [`reject_trybuild_filter`] applies, over any argument sequence.
///
/// Split out because the process's own arguments are whatever the test runner
/// was given, and a regression test cannot set those. The caller above passes
/// the real list; the tests pass the lists a filtered and an unfiltered run
/// would produce.
///
/// # Errors
///
/// As [`reject_trybuild_filter`].
fn trybuild_filter(arguments: impl IntoIterator<Item = String>) -> io::Result<()> {
    const PREFIX: &str = "trybuild=";
    let filter = arguments
        .into_iter()
        .find(|argument| argument.starts_with(PREFIX) && argument != PREFIX);
    filter.map_or(Ok(()), |filter| {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "preparation must queue every probe, but this run filters trybuild fixtures with \
                 `{filter}`. Re-run the preparation without a `trybuild=` argument: a filtered \
                 run would write a complete stamp from a partial set of probes, and the timed \
                 case would then compile the missing graph inside its own deadline."
            ),
        ))
    })
}

#[cfg(test)]
mod tests;
