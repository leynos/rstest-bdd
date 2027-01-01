//! What the input walk excludes, and the fixed markers it hashes.
//!
//! The names and strings here are what make the digest mean "these inputs and
//! no others": build output and the preparation's own stamp are skipped, and
//! the markers make a directory's shape part of the hash rather than only the
//! sequence of names in it. They live apart from the walk so they can be read
//! — and changed — without the traversal around them.

use std::{io, path::Path};

use cap_std::fs::Dir;

use super::super::stamp::PREPARED_FILE_SUFFIX;

/// Directory names that hold build output rather than fixture inputs.
///
/// `target` holds the nested build's artefacts, `wip` holds `trybuild`'s
/// scratch files and `.git` holds version control state. None of them changes
/// what the fixture compiles.
const BUILD_OUTPUT_ENTRIES: [&str; 3] = ["target", "wip", ".git"];

/// Suffix of the profile files an instrumented test binary writes.
///
/// `-Cinstrument-coverage` makes every test binary drop a
/// `<name>_<hash>_<pid>.profraw` beside the working directory it ran in, and
/// the working directory here is the crate whose test just ran — inside the
/// `crates` root this walk hashes. The name carries the process id, so each
/// instrumented run writes a *new* file rather than overwriting one: the tree
/// changes on every covered run without a source byte changing.
///
/// A coverage profile records what the test executed. It is runtime output,
/// exactly like `target`, and nothing the fixture compiles reads it. Counting
/// it made a stamp written by the preparation stale by the time its consumers
/// ran under `cargo llvm-cov` — the preparation wrote the stamp, then the
/// instrumented binaries it had just been asked about added profiles, and the
/// gate refused the stamp with an empty evicted list, which is the signature
/// of a fingerprint mismatch rather than missing artefacts. Hosted coverage
/// runs hit this on all three lanes; a plain run never writes a profile at
/// all, so it could not reproduce.
const COVERAGE_PROFILE_SUFFIX: &str = ".profraw";

/// Whether an entry name is build output rather than an input.
///
/// The stamp files the preparation module writes are excluded too: they name
/// the fingerprint computed from these inputs, so counting them would make
/// every preparation invalidate the fingerprint that describes it.
pub(super) fn is_build_output(name: &str) -> bool {
    BUILD_OUTPUT_ENTRIES.contains(&name)
        || name.ends_with(PREPARED_FILE_SUFFIX)
        || name.ends_with(COVERAGE_PROFILE_SUFFIX)
}

/// Marker hashed where a link re-enters a directory already on the walk.
///
/// Without it a cyclic descent and an empty directory would contribute the
/// same bytes, so two genuinely different trees would share a hash. The marker
/// is a fixed string rather than the resolved path of the directory it cuts,
/// because the hash has to be reproducible from the checkout alone.
pub(super) const CYCLE_MARKER: &str = "symlink-cycle";

/// Marker hashed once a directory's entries have all been walked.
///
/// Without it the walk records names and contents but never records where one
/// directory's entries stopped and the next began, so two different trees can
/// feed the hasher the same sequence. Moving `tests/check.rs` to
/// `src/tests/check.rs` beside an unchanged `src/lib.rs` is exactly that: both
/// trees emit `src`, `lib.rs`, `tests` and `check.rs`, in that order, and
/// nothing in either stream says whether `tests` sits beside `src` or inside
/// it. A fixed string rather than a path, for the reason [`CYCLE_MARKER`]
/// gives: the hash has to be reproducible from the checkout, and a resolved
/// path would also make the stamp depend on the platform's separator.
pub(super) const DIRECTORY_END: &str = "directory-end";

/// Markers naming what an entry is, hashed before its body.
///
/// A directory and a file of the same name are different inputs — one holds
/// further entries, the other holds bytes — but neither their names nor their
/// bodies have to say so. An empty file contributes only a zero length and an
/// empty directory contributes only `DIRECTORY_END`, and treating those two
/// as the same would let a stamp survive an entry changing kind. Naming the
/// kind makes that distinction explicit instead of incidental, and does it
/// without depending on the platform's separator or on `read_dir` order.
pub(super) const KIND_FILE: &str = "file";
/// See [`KIND_FILE`].
pub(super) const KIND_DIRECTORY: &str = "directory";
/// See [`KIND_FILE`].
pub(super) const KIND_SYMLINK: &str = "symlink";
/// See [`KIND_FILE`].
pub(super) const KIND_OTHER: &str = "other";

/// Hash the provenance of a file the caller named as a root itself.
///
/// Every root passed to [`input_hash`](super::input_hash) is hashed by its own
/// path, and the walk beneath a directory root is not: a directory's entries
/// are hashed by the name the tree gives them, so the hash stays reproducible
/// from the checkout. A root named as a file is different, because nothing
/// above it is hashed at all — and for a Cargo configuration file, where the
/// file lives is part of what it means. `build.rustc` and other path-valued
/// keys resolve against the configuration's own directory, so the same bytes in
/// a different directory select a different compiler.
///
/// This is the provenance half of the reading; the walk's `hash_entry` is
/// where it is applied.
pub(super) const PROVENANCE_KIND: &str = "named-root";

/// The tag file Cargo writes at the root of every target directory it creates.
///
/// Its first line is the standard cache-directory signature from
/// <https://bford.info/cachedir/>, so the walk recognizes a target tree by its
/// tag rather than by a basename.
const CACHE_DIR_TAG_FILE: &str = "CACHEDIR.TAG";

/// The signature line a Cargo cache directory tag carries.
const CACHE_DIR_SIGNATURE_PREFIX: &str = "Signature: 8a477f597d28d172789f06886806bc55";

/// Whether `directory` is a cache tree Cargo tagged as build output.
///
/// Cargo writes this tag into whichever target directory the build resolved —
/// `target/` by default, but also an inherited `CARGO_TARGET_DIR` or a
/// `build.target-dir` from configuration — so only the tagged tree is skipped,
/// whatever its name. A custom target directory beneath a hashed source tree
/// would otherwise put the published record and every compiler artefact inside
/// the input hash, and the record would invalidate the key it was written
/// under. The first line must carry the Cargo signature.
///
/// # Errors
///
/// Returns the read error when the tag file exists but cannot be read.
pub(super) fn is_cache_directory(directory: &Dir) -> io::Result<bool> {
    match directory.read_to_string(CACHE_DIR_TAG_FILE) {
        Ok(contents) => Ok(has_cache_signature(&contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether the entry `name` below `parent` is a directory carrying Cargo's
/// cache tag.
///
/// A symbolic link at the name is not treated as a tagged directory here: the
/// walk resolves links through its own counted resolver, and a tagged target
/// is skipped when the link is followed. Checking only classified directories
/// keeps the capability's tag read inside the directory it belongs to.
///
/// # Errors
///
/// Returns the read error when the entry cannot be classified or the tag file
/// exists but cannot be read.
pub(super) fn is_cache_entry(parent: &Dir, name: &std::ffi::OsStr) -> io::Result<bool> {
    if !parent.symlink_metadata(name)?.is_dir() {
        return Ok(false);
    }
    let tag = Path::new(name).join(CACHE_DIR_TAG_FILE);
    match parent.read_to_string(tag) {
        Ok(contents) => Ok(has_cache_signature(&contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `contents` starts with Cargo's cache-directory signature line.
fn has_cache_signature(contents: &str) -> bool {
    contents
        .lines()
        .next()
        .is_some_and(|line| line.starts_with(CACHE_DIR_SIGNATURE_PREFIX))
}
