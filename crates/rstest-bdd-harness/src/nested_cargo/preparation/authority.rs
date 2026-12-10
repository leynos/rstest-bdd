//! The preparation module's single point of ambient-authority access.
//!
//! Every other module in `preparation` names its filesystem work below a
//! capability — a [`Dir`] opened at a root the caller named, with paths passed
//! relative to it. A capability cannot be inherited from nowhere, so the opens
//! themselves use the process's ambient authority, and they live here.
//!
//! [`canonical_path`] belongs here for a second reason: the operating system,
//! not a single directory, defines its behaviour. The input walk uses it for the
//! two questions a capability cannot answer — the identity it compares its
//! ancestor stack against, and the target of a symbolic link whose destination
//! lies outside the directory holding the link.
//!
//! Keeping that here is what makes the expansion auditable: a caller that has
//! to leave its capability must name this function, and the function documents
//! why. Everything else in the module can only act on names below a handle it
//! was given.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use cap_std::{
    ambient_authority,
    fs::{Dir, Metadata},
};

mod resolver;

// Re-exported so callers keep naming the boundary module; the resolver is a
// child so neither file crosses the line budget on its own.
pub(super) use resolver::{canonical_path, requires_directory};

/// The number of symbolic links one path may traverse.
///
/// The bound is the conventional `ELOOP` limit: a link chain longer than this
/// is a loop rather than a spelling, and refusing it keeps the resolver finite.
pub(super) const MAX_SYMLINK_TRAVERSALS: usize = 40;

/// Open `path` as a directory capability.
///
/// # Errors
///
/// Returns the operating system's error when `path` cannot be opened as a
/// directory. A missing path is [`io::ErrorKind::NotFound`] and a regular file
/// is [`io::ErrorKind::NotADirectory`], on both Unix and Windows.
pub(super) fn open_dir(path: &Path) -> io::Result<Dir> {
    Dir::open_ambient_dir(path, ambient_authority())
}

/// Open `path`'s containing directory as a capability, with its final name.
///
/// The name is returned separately because a capability cannot be asked about
/// its own path; callers pass the name to the capability's methods and keep the
/// original path only for diagnostics.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] when `path` has no final component,
/// and otherwise as [`open_dir`].
pub(super) fn open_parent(path: &Path) -> io::Result<(Dir, OsString)> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("path {} has no final component", path.display()),
        )
    })?;
    // A single-component relative path has an empty parent, which names this
    // process's directory; passing "" to the operating system would fail.
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok((open_dir(parent)?, name.to_os_string()))
}

/// Create `path` and every missing ancestor, then open it as a capability.
///
/// A `Dir` cannot create the directory it is opened on, so creation reaches
/// through the parent's authority first. The stamp's directory is the one
/// place the preparation creates a tree before writing into it.
///
/// # Errors
///
/// Returns the operating system's error when the directory cannot be created
/// or opened.
pub(super) fn create_dir_all(path: &Path) -> io::Result<Dir> { create_below_ancestor(path) }

/// Create `path` and every missing component beneath the nearest open handle.
///
/// The search climbs from `path` until a directory opens, then creates each
/// missing component relative to the handle it reached and descends into it.
/// No step names an ambient path: the only ambient moment is opening the
/// nearest existing ancestor, which is the boundary's whole purpose.
///
/// # Errors
///
/// As [`create_dir_all`]. A path that cannot be made absolute, or a component
/// that exists as a file, is reported rather than skipped.
fn create_below_ancestor(path: &Path) -> io::Result<Dir> {
    let (mut directory, mut missing) = nearest_existing_ancestor(path)?;
    for name in missing.drain(..) {
        directory = create_and_enter(&directory, &name)?;
    }
    Ok(directory)
}

/// Open the nearest existing ancestor of `path`, with the names to create.
///
/// The names are returned outermost first, the order they must be created in.
///
/// # Errors
///
/// As [`create_dir_all`]: a path with no root to climb to, or a fault other
/// than absence, is reported rather than skipped.
fn nearest_existing_ancestor(path: &Path) -> io::Result<(Dir, Vec<OsString>)> {
    let mut missing = Vec::new();
    let mut current = path.to_path_buf();
    loop {
        match open_dir(&current) {
            Ok(directory) => {
                missing.reverse();
                return Ok((directory, missing));
            }
            Err(error) => {
                let (parent, name) = climb_step(&current, error)?;
                missing.push(name);
                current = parent;
            }
        }
    }
}

/// The parent spelling and missing name for one step of the ancestor climb.
///
/// A fault other than absence, a path with no final name, or a path with no
/// parent is returned unchanged: the climb has nothing left to try.
///
/// # Errors
///
/// Returns `error` when the step cannot be taken.
fn climb_step(current: &Path, error: io::Error) -> io::Result<(PathBuf, OsString)> {
    if error.kind() != io::ErrorKind::NotFound {
        return Err(error);
    }
    let Some(name) = current.file_name().map(OsStr::to_os_string) else {
        return Err(error);
    };
    let Some(parent) = current.parent() else {
        return Err(error);
    };
    // A one-component relative path has an empty parent, which names this
    // process's directory; the operating system cannot open "".
    let parent = if parent.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        parent.to_path_buf()
    };
    Ok((parent, name))
}

/// Create `name` below `directory` and open what it created.
///
/// # Errors
///
/// Returns the operating system's error when the name cannot be created (for
/// instance because a file is in the way) or reopened.
fn create_and_enter(directory: &Dir, name: &OsStr) -> io::Result<Dir> {
    match directory.create_dir(name) {
        Ok(()) => (),
        // Another creator won the race; the directory is what was wanted.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error),
    }
    directory.open_dir(name)
}

/// The metadata of `path`, following symbolic links with the operating
/// system's rules.
///
/// A capability's own `metadata` follows a link too, but refuses one whose
/// target lies outside it. A configuration file or a record directory linked
/// to another tree would then be misreported as absent or skipped. This
/// resolves the path first and asks the target's parent, which is the module's
/// documented re-anchoring.
///
/// # Errors
///
/// As [`canonical_path`] for the resolution, and as [`Dir::metadata`] for the
/// final lookup. A missing path is [`io::ErrorKind::NotFound`].
pub(super) fn metadata(path: &Path) -> io::Result<Metadata> {
    let target = canonical_path(path)?;
    match open_parent(&target) {
        Ok((parent, name)) => parent.metadata(&name),
        // A filesystem root has no final component, but it is a directory.
        // The record-directory scan accepted it through `Path::is_dir`, so
        // the capability lookup has to answer the same way.
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
            let directory = open_dir(&target)?;
            directory.metadata(".")
        }
        Err(error) => Err(error),
    }
}

/// Read `path` as text, following a symbolic link out of its directory.
///
/// A capability refuses a link whose target lies outside it, while the stamp
/// read before the conversion followed such a link with
/// [`std::fs::read_to_string`]. Resolving the path first is this module's
/// documented re-anchoring, and keeps a stamp reached through an outward link
/// readable.
///
/// # Errors
///
/// As [`canonical_path`] for the resolution, and as [`Dir::read_to_string`]
/// for the final read. A missing path is [`io::ErrorKind::NotFound`].
pub(super) fn read_to_string(path: &Path) -> io::Result<String> {
    let target = canonical_path(path)?;
    let (parent, name) = open_parent(&target)?;
    parent.read_to_string(&name)
}

#[cfg(test)]
mod prop_tests;
#[cfg(test)]
mod tests;
