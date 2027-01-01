//! Resolving a symbolic link target from the capability that listed the link.
//!
//! A relative link's target names a position relative to the directory holding
//! the link, so the handle that listed the link is the authority the target
//! lives under. Reading the link through that handle while resolving its
//! target from the directory's logical path would mix two trees wherever the
//! path was replaced after the handle was opened: the link's text would come
//! from the listed tree and its target from whatever now sits at the old
//! path. This module walks the target's components through handles instead —
//! `.` stays, `..` ascends with the handle-relative parent open, and a normal
//! component is examined and entered below the handle reached so far.
//!
//! The input hash and the fingerprint-record inspection share this resolver.
//! Both resolve a link from the capability that listed it, so a record
//! directory reached by a relative or escaping link is read through the same
//! handle-bound walk as a hashed input, and neither reopens a replaceable
//! logical path.
//!
//! A link whose target is rooted or absolute has no position relative to the
//! listing directory: its meaning is the path itself, which is what Cargo reads.
//! On Unix every rooted target walks from its volume root through the same
//! handle-bound walk, so a final `.` keeps its search check for opened and
//! named targets alike; on Windows the authority boundary canonicalizes the
//! target and opens or names it below its parent. A relative chain reaching an
//! absolute link re-anchors at that root. A Windows target with a root and no
//! drive prefix (`\foo`) anchors at the root of the listing's volume, read from
//! that handle, not the process drive; one with a drive prefix but no root
//! (`C:foo`) is expanded by [`std::path::absolute`], as the baseline did.
//!
//! Every failure propagates as the operating system reports it; there is no
//! logical-path fallback, so a target that cannot be bound is refused rather
//! than read from a possibly different tree.

use std::{ffi::OsString, io, path::Path};

use cap_std::fs::Dir;

use super::authority;

#[cfg(all(test, unix))]
mod open_tests;
mod parts;
mod policy;
mod walk;

#[cfg(windows)]
use parts::{is_root_relative, resolve_root_relative};
use parts::{is_rooted, resolve_rooted};
use policy::{DirectoryTarget, FinalPolicy};
use walk::resolve_relative;

/// What a link target resolves to, still bound to the handles that reached it.
pub(in crate::nested_cargo::preparation) enum Target {
    /// The target is a directory, open as a capability.
    Directory(Dir),
    /// The target is an entry, named below its open parent.
    ///
    /// The parent handle travels with the name so the caller's metadata and
    /// content read happen through the same directory the resolution reached.
    /// `requires_directory` is set when the target was spelled with a
    /// trailing separator: a caller reading the entry must keep requiring a
    /// directory rather than accept a regular file that replaced it.
    Entry {
        /// The capability on the directory holding the target.
        parent: Dir,
        /// The target's own name below `parent`.
        name: OsString,
        /// Whether the target was required by its spelling to be a directory.
        requires_directory: bool,
    },
}

/// Resolve `target`, the raw contents of a link that `listing` holds.
///
/// `listing` is the capability on the directory that listed the link. A
/// relative target starts there, and a Windows root-relative target is anchored
/// at the volume root read from that handle. An absolute or prefix-carrying
/// target has its own position and goes through the authority boundary.
///
/// # Errors
///
/// Returns the read error when the target cannot be examined, the platform's
/// loop error when the chain traverses more than
/// [`authority::MAX_SYMLINK_TRAVERSALS`] links, [`io::ErrorKind::NotFound`]
/// when the target is missing or empty, and [`io::ErrorKind::NotADirectory`]
/// when a directory was required. The link holding `target` counts as the
/// first traversal, so one fewer than [`authority::MAX_SYMLINK_TRAVERSALS`]
/// further links resolve and that many report the loop error.
pub(in crate::nested_cargo::preparation) fn resolve(
    listing: &Dir,
    target: &Path,
) -> io::Result<Target> {
    resolve_fresh(listing, target, DirectoryTarget::Opened)
}

/// Resolve `target` on a fresh budget whose first link is the caller-read one.
fn resolve_fresh(
    listing: &Dir,
    target: &Path,
    directory_target: DirectoryTarget,
) -> io::Result<Target> {
    let mut traversals = authority::link_traversed();
    resolve_with(listing, target, &mut traversals, directory_target)
}

/// Resolve `target` while carrying a link-traversal count across components.
///
/// The operating system counts every link in one path against a single bound.
/// A caller resolving one component at a time, such as stamp-directory
/// creation, passes its own count; accounting for the link holding `target` is
/// the caller's responsibility. Errors are [`resolve`]'s.
pub(in crate::nested_cargo::preparation) fn resolve_counting(
    listing: &Dir,
    target: &Path,
    traversals: &mut usize,
) -> io::Result<Target> {
    resolve_with(listing, target, traversals, DirectoryTarget::Opened)
}

/// Resolve `target` and return a directory as the entry below its parent.
///
/// A caller that reads the target as a file must not have the resolver open a
/// directory with a search-only capability: Linux opens a directory
/// capability with `O_PATH`, which needs no permission on the directory
/// itself, while `std::fs::read_to_string` opens it for reading and reports
/// `EACCES` for an unreadable directory and `EISDIR` for a readable one,
/// including one whose mode denies search. Returning the parent handle and
/// name lets the caller open the entry with the baseline's read access; a
/// target ending in `.` stays an opened handle. A spelling that required a
/// directory keeps that requirement in the entry's `requires_directory`.
///
/// # Errors
///
/// As [`resolve`], counting the link holding `target` as its first traversal.
pub(in crate::nested_cargo::preparation) fn resolve_named(
    listing: &Dir,
    target: &Path,
) -> io::Result<Target> {
    resolve_fresh(listing, target, DirectoryTarget::Named)
}

/// Resolve `target`, opening a final directory or naming it below its parent.
fn resolve_with(
    listing: &Dir,
    target: &Path,
    traversals: &mut usize,
    directory_target: DirectoryTarget,
) -> io::Result<Target> {
    if target.as_os_str().is_empty() {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    #[cfg(windows)]
    if is_root_relative(target) {
        return resolve_root_relative(listing, target, traversals, directory_target);
    }
    if is_rooted(target) {
        return resolve_rooted(target, traversals, directory_target);
    }
    let policy = FinalPolicy::for_target(target, directory_target);
    resolve_relative(listing.try_clone()?, target, traversals, policy)
}
