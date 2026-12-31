//! Resolving a path to the directory capability the walk reached.
//!
//! Kept beside the resolver because it is the resolver that counts the links
//! and holds the capability; the input walk needs the handle and the count
//! together, never a directory reopened by its canonical spelling.

use std::{ffi::OsString, io, path::Path};

use cap_std::fs::Dir;

use super::Resolver;

/// Resolve `path` and return the capability on the directory it names.
///
/// `path` itself is the directory to open; a symbolic link at its final name is
/// followed. The returned capability is the one the resolver's own walk reached
/// and counted links for, like the parent handle [`resolve_parent_counting`]
/// returns, so the link count describes the tree the handle reaches. A `..`
/// step uses the handle's own parent operation, so it stays bound to the tree
/// the walk has reached.
///
/// # Errors
///
/// As [`canonical_path`](super::canonical_path), and the operating system's
/// error when the final component is not a directory.
pub(in crate::nested_cargo::preparation) fn resolve_dir_counting(
    path: &Path,
    traversals: &mut usize,
) -> io::Result<Dir> {
    let resolver = Resolver::for_lookup(path, traversals)?.require_directory();
    resolver.resolve_dir()
}

/// The containing directory capability the resolver reached and the final
/// component's name.
pub(in crate::nested_cargo::preparation) struct ResolvedParent {
    /// The capability on the resolved parent directory.
    pub(in crate::nested_cargo::preparation) directory: Dir,
    /// The final component, which names the entry below `directory`.
    pub(in crate::nested_cargo::preparation) name: OsString,
}

/// Resolve `path` and return the capability on its containing directory, with
/// the final component's name.
///
/// The handle is the one the resolver's own walk reached while it counted the
/// links, not a directory reopened by its canonical spelling, so a replacement
/// at that spelling cannot separate the link count from the tree it describes.
/// The final component is not opened and may be a file or a link.
///
/// # Errors
///
/// As [`canonical_path`](super::canonical_path) for the parent components, and
/// the operating system's error when a component cannot be examined. A path
/// with no final component is [`io::ErrorKind::InvalidInput`].
pub(in crate::nested_cargo::preparation) fn resolve_parent_counting(
    path: &Path,
    traversals: &mut usize,
) -> io::Result<ResolvedParent> {
    let resolver = Resolver::for_lookup(path, traversals)?;
    resolver.resolve_parent()
}
