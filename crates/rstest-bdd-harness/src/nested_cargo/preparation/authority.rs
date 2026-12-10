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

use std::{ffi::OsString, io, path::Path};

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
pub(super) fn create_dir_all(path: &Path) -> io::Result<Dir> {
    Dir::create_ambient_dir_all(path, ambient_authority())?;
    open_dir(path)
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
