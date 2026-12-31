//! Small handle-relative helpers for the link-target resolver.
//!
//! The resolver in the parent module walks a link's target component by
//! component. These helpers open an intermediate component, open a volume root
//! for a rooted target, spell the component stack, and report a trailing
//! separator's refusal. Keeping them in a child module leaves the parent file
//! within the line budget while both files remain one resolver.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Component, Path},
};

use cap_std::fs::Dir;

#[cfg(unix)]
use super::walk::RelativeWalk;
use super::{
    super::authority,
    Target,
    policy::{DirectoryTarget, FinalPolicy},
};

/// Open `name` below `directory` as an intermediate path component without
/// following a link.
///
/// Returns `Ok(None)` when the component is a symbolic link, so the caller can
/// follow it and charge its link to the traversal count instead of letting
/// the kernel follow it for free.
///
/// # Errors
///
/// Returns the operating system's error when the component cannot be opened
/// as a directory. On Windows a missing descendant of a file is reported as
/// [`io::ErrorKind::NotFound`], matching `std::fs::canonicalize`, exactly as
/// the authority resolver maps it.
pub(super) fn open_child(directory: &Dir, name: &OsStr) -> io::Result<Option<Dir>> {
    match authority::open_dir_nofollow(directory, name) {
        Ok(child) => Ok(Some(child)),
        Err(error) => {
            if is_symlink(directory, name) {
                return Ok(None);
            }
            #[cfg(windows)]
            if error.kind() == io::ErrorKind::NotADirectory {
                return Err(io::Error::new(io::ErrorKind::NotFound, error));
            }
            Err(error)
        }
    }
}

/// Whether `name` below `directory` is now a symbolic link.
pub(super) fn is_symlink(directory: &Dir, name: &OsStr) -> bool {
    directory
        .symlink_metadata(name)
        .is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// Open the volume root a rooted link target names and queue its remainder.
///
/// An absolute target carries its own volume root; a Windows drive-relative
/// target (`C:foo`) is expanded by [`std::path::absolute`] first, as the
/// baseline resolved it. Windows root-relative targets are handled by
/// [`RelativeWalk::follow`] before this is reached, because their root is the
/// listing handle's volume rather than the process's drive. The returned
/// components are reversed for the pending stack.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] when the rooted target has no
/// volume root, and the operating system's error when that root cannot be
/// opened.
pub(super) fn reanchor(target: &Path) -> io::Result<(Dir, Vec<OsString>)> {
    let absolute = std::path::absolute(target)?;
    let Some((volume, rest)) = authority::split_volume(&absolute) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("symbolic link {} has no volume root", target.display()),
        ));
    };
    let directory = authority::open_dir(&volume)?;
    Ok((directory, rest.into_iter().rev().collect()))
}

/// Whether `path` anchors at a root rather than relative to the current place.
///
/// A Windows path with a drive prefix but no root (`C:foo`) is also anchored
/// at a volume, so a target in that form routes with the rooted forms rather
/// than being treated as a component name.
pub(super) fn is_rooted(path: &Path) -> bool {
    path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_)))
}

/// `path`'s components reversed for the pending stack.
///
/// A root-relative target's root marker names the volume root the walk has
/// already anchored on, so it is not queued as a component name.
pub(super) fn reversed_components(path: &Path) -> Vec<OsString> {
    path.components()
        .rev()
        .filter(|component| !matches!(component, Component::Prefix(_) | Component::RootDir))
        .map(|component| component.as_os_str().to_os_string())
        .collect()
}

/// Whether `path` ends in a `.` component, ignoring trailing separators.
///
/// [`Path::components`] drops `.` components, so a caller that needs the
/// operating system's search-permission check for a final `.` records it
/// before taking the path apart. Resolving `.` inside a directory requires
/// search permission on that directory, while opening it by name requires
/// none; a target such as `locked/.` therefore fails with `EACCES` on a
/// readable non-searchable `locked`, where `locked` alone reads far enough to
/// fail with `EISDIR`. Windows cancels a final `.` lexically, so it imposes no
/// search check there. A final `..` needs no record: resolving it already
/// requires search permission on the directory being left.
pub(super) fn ends_with_dot(path: &Path) -> bool {
    if cfg!(windows) {
        return false;
    }
    let mut trimmed = path.as_os_str().as_encoded_bytes();
    while let Some(rest) = trimmed.strip_suffix(b"/") {
        trimmed = rest;
    }
    trimmed == b"." || trimmed.ends_with(b"/.")
}

/// Whether `path` is a Windows root-relative path (`\foo`).
///
/// Windows distinguishes a path with a root and no drive prefix from an
/// absolute path (`C:\foo` or `\\server\share\foo`). Such a target is relative
/// to the volume containing the link, not to the process's current drive.
#[cfg(windows)]
pub(super) fn is_root_relative(path: &Path) -> bool { path.has_root() && !path.is_absolute() }

/// Resolve a Windows root-relative target from `listing`'s volume root.
///
/// The volume root is read from the listing handle rather than from a logical
/// path, so the target follows the volume of the tree that was listed even if
/// that tree was renamed or replaced.
#[cfg(windows)]
pub(super) fn resolve_root_relative(
    listing: &Dir,
    target: &Path,
    traversals: &mut usize,
    directory_target: DirectoryTarget,
) -> io::Result<Target> {
    let policy = FinalPolicy::for_target(target, directory_target);
    let volume = authority::volume_root(listing)?;
    super::walk::resolve_relative(authority::open_dir(&volume)?, target, traversals, policy)
}

/// Resolve an absolute or prefix-carrying target at the authority boundary.
///
/// The baseline resolved such a target with the operating system's own rules
/// and then opened it; that position is the link's own meaning rather than the
/// listing directory's, and the authority boundary owns that expansion. On
/// Unix every rooted target walks from its volume root through the same
/// handle-bound walk as a relative target, so a final `.` keeps the search
/// check it performs for opened and named targets alike. On Windows the
/// authority resolver canonicalizes the target; a named target is named below
/// its open parent, carrying the spelling's directory requirement (a trailing
/// separator) into that read.
pub(super) fn resolve_rooted(
    target: &Path,
    traversals: &mut usize,
    directory_target: DirectoryTarget,
) -> io::Result<Target> {
    #[cfg(unix)]
    {
        let policy = FinalPolicy::for_target(target, directory_target);
        resolve_from_root(target, traversals, policy)
    }
    #[cfg(not(unix))]
    {
        let (resolved, requires_directory) =
            authority::canonical_path_requiring_directory(target, traversals)?;
        match directory_target {
            DirectoryTarget::Opened => opened_rooted(&resolved),
            DirectoryTarget::Named => named_rooted(&resolved, requires_directory),
        }
    }
}

/// Open an already-canonicalized rooted target, naming a file below its parent.
#[cfg(not(unix))]
fn opened_rooted(resolved: &Path) -> io::Result<Target> {
    match authority::open_dir(resolved) {
        Ok(directory) => Ok(Target::Directory(directory)),
        Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
            let (parent, name) = authority::open_parent(resolved)?;
            Ok(Target::Entry {
                parent,
                name,
                requires_directory: false,
            })
        }
        Err(error) => Err(error),
    }
}

/// Name an already-canonicalized rooted target below its open parent.
///
/// A filesystem root has no final component, so it stays an opened directory.
/// `requires_directory` keeps a trailing-separator requirement from the
/// target's spelling, so a named read still refuses a regular file that
/// replaced the directory after resolution.
#[cfg(not(unix))]
fn named_rooted(resolved: &Path, requires_directory: bool) -> io::Result<Target> {
    match authority::open_parent(resolved) {
        Ok((parent, name)) => Ok(Target::Entry {
            parent,
            name,
            requires_directory,
        }),
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
            Ok(Target::Directory(authority::open_dir(resolved)?))
        }
        Err(error) => Err(error),
    }
}

/// Resolve a rooted target by walking from its volume root through handles.
///
/// Every rooted target routes here on Unix so a final `.` keeps its search
/// check through every symbolic link in the target, exactly as a relative
/// target does. The authority boundary supplies the volume root.
///
/// # Errors
///
/// As [`super::resolve`], and [`io::ErrorKind::InvalidInput`] when the target
/// has no volume root.
#[cfg(unix)]
pub(super) fn resolve_from_root(
    target: &Path,
    traversals: &mut usize,
    policy: FinalPolicy,
) -> io::Result<Target> {
    let absolute = std::path::absolute(target)?;
    let Some((volume, pending)) = authority::split_volume(&absolute) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("symbolic link {} has no volume root", target.display()),
        ));
    };
    let root = authority::open_dir(&volume)?;
    RelativeWalk::from_pending(
        root,
        pending.into_iter().rev().collect(),
        traversals,
        policy,
    )
    .resolve()
}
