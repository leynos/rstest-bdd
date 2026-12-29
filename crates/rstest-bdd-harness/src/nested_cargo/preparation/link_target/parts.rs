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

use super::super::authority;

/// Open `name` below `directory` as an intermediate path component.
///
/// # Errors
///
/// Returns the operating system's error when the component cannot be opened
/// as a directory. On Windows a missing descendant of a file is reported as
/// [`io::ErrorKind::NotFound`], matching `std::fs::canonicalize`, exactly as
/// the authority resolver maps it.
pub(super) fn open_child(directory: &Dir, name: &OsStr) -> io::Result<Dir> {
    match directory.open_dir(name) {
        Ok(child) => Ok(child),
        #[cfg(windows)]
        Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
            Err(io::Error::new(io::ErrorKind::NotFound, error))
        }
        Err(error) => Err(error),
    }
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

/// The refusal a trailing separator on a non-directory reports.
pub(super) fn not_a_directory(name: &OsStr) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotADirectory,
        format!("{} is not a directory", name.to_string_lossy()),
    )
}
