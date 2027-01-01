//! The preparation module's single point of ambient-authority access.
//!
//! Every other module in `preparation` names its filesystem work below a
//! capability — a [`Dir`] opened at a root the caller named, with paths passed
//! relative to it. A capability cannot be inherited from nowhere, so the opens
//! themselves use the process's ambient authority, and they live here.
//!
//! [`canonical_path`] belongs here for a second reason: the operating system,
//! not a single directory, defines its behaviour. The shared `link_target`
//! resolver uses it for a symbolic link target on Windows, where an absolute
//! target has its own position rather than relative to the directory holding
//! the link. A relative link target is resolved through handles by
//! `link_target`, using [`open_parent_dir`] when it climbs; on Unix a rooted
//! target walks from its volume root through the same handles, and a Windows
//! root-relative target uses `volume_root` to find the root of the volume
//! holding the directory handle that listed the link.
//!
//! [`directory_identity`] is here for a related reason. The operating system
//! defines which directories are the same, and on Windows only a handle query
//! can answer it on stable Rust; the `identity` child module queries the
//! capability the walk already holds, so the answer belongs to the tree that
//! was read.
//!
//! Keeping that here is what makes the expansion auditable: a caller that has
//! to leave its capability must name this module, and its functions document
//! why. Everything else in the module can only act on names below a handle it
//! was given.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use cap_std::{
    ambient_authority,
    fs::{Dir, Metadata},
};

mod identity;
mod limits;
mod resolver;

// Re-exported so callers keep naming the boundary module; the resolver and
// identity query are children so no file crosses the line budget on its own.
pub(super) use identity::{DirectoryIdentity, directory_identity};
pub(super) use limits::{MAX_CANONICALIZE_TRAVERSALS, MAX_SYMLINK_TRAVERSALS};
#[cfg(windows)]
pub(super) use resolver::canonical_path_requiring_directory;
#[cfg(windows)]
pub(super) use resolver::volume_root;
pub(super) use resolver::{
    ResolvedParent,
    canonical_path,
    exists_error,
    loop_error,
    not_a_directory,
    requires_directory,
    resolve_dir_counting,
    resolve_parent_counting,
    split_volume,
};

/// Resolve `path` as the operating system's own path lookup would.
///
/// The bound is the kernel's lookup limit rather than `realpath`'s, so a
/// caller whose baseline was `std::fs::metadata` or `std::fs::read_to_string`
/// keeps that baseline's link refusal on every platform. Errors are
/// [`canonical_path`]'s with this bound.
///
/// # Errors
///
/// As [`canonical_path`], and an error saying too many links were followed
/// when the path traverses more than [`MAX_SYMLINK_TRAVERSALS`] of them.
pub(super) fn lookup_path(path: &Path) -> io::Result<PathBuf> {
    let mut traversals = 0;
    lookup_path_counting(path, &mut traversals)
}

/// Resolve `path` from `traversals` links already followed by an enclosing
/// lookup, returning the total count including any link in `path`.
///
/// The baseline looked the whole path up at once, so links in an ancestor
/// path and the final entry share one budget. A caller that resolved the
/// ancestor separately passes its count here rather than starting over.
///
/// # Errors
///
/// As [`lookup_path`].
pub(super) fn lookup_path_counting(path: &Path, traversals: &mut usize) -> io::Result<PathBuf> {
    resolver::canonical_path_counting(path, traversals, MAX_SYMLINK_TRAVERSALS)
}

/// The traversal count of a link already read by the caller: the fresh budget
/// for resolving its target, so one fewer than [`MAX_SYMLINK_TRAVERSALS`]
/// further links resolve and that many report the loop.
pub(super) fn link_traversed() -> usize { 1 }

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

/// Open a directory entry below `directory` without following a link.
///
/// The entry is opened through the capability that named it. A link that
/// replaced a classified directory before the open is refused rather than
/// followed by the kernel, so the caller can classify and count it instead of
/// entering a tree without charging the walk's link budget. `cap_fs_ext::DirExt`
/// provides the operation, which cap-std's own `Dir` does not expose; this
/// wrapper keeps the dependency at the boundary and lets callers outside the
/// authority module use it.
///
/// # Errors
///
/// Returns the operating system's error when the entry cannot be opened as a
/// directory, including the error a link at the entry name produces.
pub(super) fn open_dir_nofollow(directory: &Dir, name: &std::ffi::OsStr) -> io::Result<Dir> {
    use cap_fs_ext::DirExt as _;

    directory.open_dir_nofollow(name)
}

/// Open a file entry below `directory` without following a link.
///
/// The open refuses a symbolic link at the final name, so a link that replaced
/// a classified file before the read is discovered rather than followed for
/// free. The caller reclassifies the entry as a link and charges it to its
/// traversal count. `cap_fs_ext::OpenOptionsFollowExt` exposes the follow mode
/// that cap-std's `Dir::open` leaves at `Yes`; the options stay inside this
/// boundary.
///
/// # Errors
///
/// Returns the operating system's error when the entry cannot be opened for
/// reading, including the error a link at the entry name produces.
pub(super) fn open_nofollow(
    directory: &Dir,
    name: &std::ffi::OsStr,
) -> io::Result<cap_std::fs::File> {
    use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt as _};

    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    directory.open_with(name, &options)
}

/// Open the parent directory of an open directory capability.
///
/// `..` is resolved by the operating system from the handle the caller already
/// holds, so the parent belongs to the tree that handle reaches rather than to
/// a logical path a replacement could occupy. cap-std exposes this only as an
/// explicitly unsandboxed operation because it leaves the directory's subtree,
/// which is why the wrapper lives at this boundary. cap-std has no
/// handle-relative parent open on Windows, so there it derives the parent from
/// the open handle's path; its directory handles also withhold delete sharing,
/// so the directory cannot be renamed underneath the query.
///
/// # Errors
///
/// Returns the operating system's error when the parent cannot be opened.
pub(super) fn open_parent_dir(directory: &Dir) -> io::Result<Dir> {
    directory.open_parent_dir(ambient_authority())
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
    let (parent, name) = split_parent(path)?;
    Ok((open_dir(&parent)?, name))
}

/// The path's parent directory spelling and final component.
///
/// `open_parent` opens the parent; the input walk also needs the spelling so
/// it can resolve the ancestor path through the kernel-bounded resolver and
/// carry that link count into the entry's own lookup. Both callers name the
/// same directory, so the split lives here.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] when `path` has no final component.
fn split_parent(path: &Path) -> io::Result<(PathBuf, OsString)> {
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
    Ok((parent.to_path_buf(), name.to_os_string()))
}

mod create;

pub(super) use create::create_dir_all;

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
/// As [`lookup_path`] for the resolution, and as [`Dir::metadata`] for the
/// final lookup. A missing path is [`io::ErrorKind::NotFound`]. The baseline
/// was `std::fs::metadata` and `Path::is_dir`, which use the kernel's lookup
/// bound, so the resolution uses [`lookup_path`] rather than
/// `canonical_path`'s `realpath`-derived bound.
pub(super) fn metadata(path: &Path) -> io::Result<Metadata> {
    let target = lookup_path(path)?;
    match open_parent(&target) {
        Ok((parent, name)) => parent.metadata(&name),
        // A filesystem root has no final component, but it is a directory.
        // The record-directory scan accepted it through `Path::is_dir`, so
        // the capability lookup has to answer the same way.
        Err(error) if is_root_refusal(&target, &error) => open_dir(&target)?.metadata("."),
        Err(error) => Err(error),
    }
}

/// Whether `open_parent` refused `error` because `target` is a filesystem root.
///
/// [`open_parent`] reports `InvalidInput` exactly when `Path::file_name`
/// finds no final component for it to split off. A canonical path has no such
/// component only when it is a filesystem root, so the refusal is the root
/// case; any other refusal, such as a missing parent, propagates.
fn is_root_refusal(target: &Path, error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::InvalidInput && target.file_name().is_none()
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
/// As [`lookup_path`] for the resolution, and as [`Dir::read_to_string`]
/// for the final read. A missing path is [`io::ErrorKind::NotFound`]. The
/// baseline was `std::fs::read_to_string`, whose lookup uses the kernel's
/// link bound. A path that resolves to a filesystem root, such as a
/// configuration link to `/`, is read through the root's own capability, so
/// the refusal is the operating system's for reading a directory.
pub(super) fn read_to_string(path: &Path) -> io::Result<String> {
    let target = lookup_path(path)?;
    match open_parent(&target) {
        Ok((parent, name)) => parent.read_to_string(&name),
        Err(error) if is_root_refusal(&target, &error) => open_dir(&target)?.read_to_string("."),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod prop_tests;
#[cfg(all(test, unix))]
mod root_tests;
#[cfg(test)]
mod tests;

/// Whether `path` names a directory, asked through the boundary.
///
/// `Path::is_dir` performs an ambient metadata lookup. This asks the boundary's
/// capability-based metadata instead and answers `false` for any error, which
/// is exactly what `Path::is_dir` answers, so a caller's fallback behaviour is
/// unchanged. It is used where a path is discovery rather than access to a
/// prepared tree: the compiler probe and the staged working-directory check.
pub(super) fn is_dir(path: &Path) -> bool { metadata(path).is_ok_and(|metadata| metadata.is_dir()) }

/// Whether `path` names a regular file, asked through the boundary.
///
/// Like [`is_dir`], this replaces an ambient metadata lookup with the
/// boundary's capability-based one and answers `false` for any error, so the
/// caller's fallback is unchanged.
pub(super) fn is_file(path: &Path) -> bool {
    metadata(path).is_ok_and(|metadata| metadata.is_file())
}
