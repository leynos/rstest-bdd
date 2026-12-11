//! The record listings a prepared profile's stamp records.
//!
//! Split from [`layout`](super) so the discovery walk, the record listings and
//! the output pairing each stay within the repository's file budget. Every
//! function here lists through a capability the caller already holds; a
//! symbolic link is read through that capability, never from an ambient path,
//! and never through a predicate that reopens a path.
//!
//! Cargo wrote a record directory as a real directory, and `Path::is_dir`
//! followed a link to one wherever it pointed. On Unix a capability refuses to
//! follow a link whose target leaves it, so an outward target is handled by the
//! authority boundary: an absolute target is opened and probed there, because
//! its position is its own, so its records are recorded as the baseline
//! recorded them. A relative target is skipped. Its position depends on where
//! the store handle currently is, and no portable, capability-only check can
//! bind that position without reopening a path a replacement could occupy. This
//! is the one divergence from `Path::is_dir`, and the ADR records it.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

use cap_std::fs::Dir;

use super::{PER_UNIT_STORE, authority};

#[cfg(test)]
pub(in crate::nested_cargo::preparation) fn entries_of(
    directory: &Path,
) -> io::Result<Vec<String>> {
    names_in(&authority::open_dir(directory)?)
}

/// The entry names in an open directory, sorted.
///
/// # Errors
///
/// Returns the read error when the directory cannot be listed or an entry
/// cannot be named.
pub(in crate::nested_cargo::preparation) fn names_in(directory: &Dir) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = directory
        .entries()?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<_>>()?;
    names.sort();
    Ok(names)
}

/// The records an open per-unit `store` holds directly, sorted.
///
/// `store_path` is the logical path the handle was opened on; it is read only
/// for the store's own name, which decides whether Cargo writes loose records
/// here at all.
///
/// # Errors
///
/// Returns the read error when the store cannot be listed or an entry's type
/// cannot be read.
pub(in crate::nested_cargo::preparation) fn loose_records_within(
    store: &Dir,
    store_path: &Path,
) -> io::Result<Vec<String>> {
    if store_path.file_name() != Some(OsStr::new(PER_UNIT_STORE)) {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in store.entries()? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// The per-unit record directories an open `store` holds, by name, sorted.
///
/// All listing and descent return to the handle. The names are kept rather
/// than paths so [`recording`](super::artefacts) can open each through the same
/// capability instead of reopening an ambient path.
///
/// # Errors
///
/// Returns the read error when the store cannot be listed or an entry's type
/// cannot be read.
pub(in crate::nested_cargo::preparation) fn record_directories_within(
    store: &Dir,
) -> io::Result<Vec<OsString>> {
    let mut directories = Vec::new();
    for entry in store.entries()? {
        let entry = entry?;
        let name = entry.file_name();
        // `Path::is_dir` followed a symbolic link wherever it pointed; the
        // capability cannot, so an outward target is decided without reopening
        // a path and a relative one is skipped. An entry that is absent or not
        // a directory is skipped, as `is_dir` skipped it.
        let is_directory = match entry.file_type() {
            Ok(file_type) if file_type.is_symlink() => link_is_directory(store, &name),
            Ok(file_type) => file_type.is_dir(),
            Err(_) => false,
        };
        if is_directory {
            directories.push(name);
        }
    }
    directories.sort();
    Ok(directories)
}

/// Whether the entry a symlink `name` points at is a record directory.
///
/// A target inside the store is answered through the capability directly. An
/// absolute outward target is asked of the authority boundary, whose metadata
/// is capability-based. Every other outcome — a relative or unreadable target,
/// or one that does not exist or is not a directory — is not a record
/// directory, which is the answer `Path::is_dir` gave.
fn link_is_directory(store: &Dir, name: &OsStr) -> bool {
    match store.metadata(name) {
        Ok(metadata) => metadata.is_dir(),
        Err(error) if is_outward(&error) => outward_record_target_is_directory(store, name),
        Err(_) => false,
    }
}

/// Whether an absolute outward link's target is a directory.
///
/// The target text is read through the capability that listed it, so the answer
/// belongs to the tree that was listed; the probe goes through the authority's
/// capability-based metadata. A relative target is not followed, because its
/// position cannot be bound to the listed tree without reopening a path that a
/// replacement could occupy.
fn outward_record_target_is_directory(store: &Dir, name: &OsStr) -> bool {
    let Ok(target) = store.read_link_contents(name) else {
        return false;
    };
    if !target.is_absolute() {
        return false;
    }
    authority::metadata(&target).is_ok_and(|metadata| metadata.is_dir())
}

/// Whether a capability refused to follow a link out of its directory.
///
/// Unix reports the refusal as [`io::ErrorKind::PermissionDenied`] and Windows
/// as [`io::ErrorKind::Unsupported`]. Both mean the target is outside the
/// listing handle and must be decided without following it there.
pub(in crate::nested_cargo::preparation) fn is_outward(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
    )
}

/// Open the directory an absolute outward link `name` in `store` names.
///
/// Only an absolute target is opened: its position is its own, so the answer
/// belongs to the tree that was listed. A relative target returns `None`. That
/// is the recorded compatibility exception: its position depends on where the
/// store handle now is, and no portable capability-only check can bind that
/// position without reopening a path a replacement could occupy.
///
/// # Errors
///
/// Returns the link read error, and the authority's error when an absolute
/// target cannot be opened.
pub(in crate::nested_cargo::preparation) fn resolve_link(
    store: &Dir,
    name: &OsStr,
) -> io::Result<Option<Dir>> {
    let target = store.read_link_contents(name)?;
    if !target.is_absolute() {
        return Ok(None);
    }
    authority::open_dir(&target).map(Some)
}
