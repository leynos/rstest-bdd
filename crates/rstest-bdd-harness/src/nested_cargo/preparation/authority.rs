//! The preparation module's single point of ambient-authority access.
//!
//! Every other module in `preparation` names its filesystem work below a
//! capability — a [`Dir`] opened at a root the caller named, with paths passed
//! relative to it. A capability cannot be inherited from nowhere, so the opens
//! themselves use the process's ambient authority, and they live here.
//!
//! [`canonical_path`] belongs here for a second reason: the operating system,
//! not a single directory, defines its behaviour. The shared `link_target`
//! resolver uses it for a symbolic link target that is rooted or absolute,
//! whose position is its own rather than relative to the directory holding the
//! link. A relative link target is resolved through handles by
//! `link_target`, using [`open_parent_dir`] when it climbs, and a Windows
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
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

use cap_std::{
    ambient_authority,
    fs::{Dir, Metadata},
};

use super::link_target::{self, Target};

mod identity;
mod resolver;

// Re-exported so callers keep naming the boundary module; the resolver and
// identity query are children so no file crosses the line budget on its own.
pub(super) use identity::{DirectoryIdentity, directory_identity};
#[cfg(windows)]
pub(super) use resolver::volume_root;
pub(super) use resolver::{
    canonical_path,
    canonical_path_counting,
    loop_error,
    requires_directory,
    split_volume,
};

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
pub(super) fn create_dir_all(path: &Path) -> io::Result<Dir> { create_components(path) }

/// Create `path` component by component beneath the volume capability.
///
/// Each component is opened when it exists and created when it does not, so a
/// later `..` ascends through a directory that exists by construction. This is
/// the ordered semantics `std::fs::create_dir_all` has, including a missing
/// component before `..`: `/tmp/missing/../stamp` creates `missing` and returns
/// `/tmp/stamp`. No step names an ambient path after the volume root is
/// opened.
///
/// # Errors
///
/// As [`create_dir_all`]. A component that exists as a file is reported as
/// `NotADirectory` rather than skipped.
fn create_components(path: &Path) -> io::Result<Dir> {
    let absolute = std::path::absolute(path)?;
    let Some((volume, components)) = split_volume(&absolute) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("path {} has no volume root", absolute.display()),
        ));
    };
    let mut creation = Creation {
        directory: open_dir(&volume)?,
        traversals: 0,
    };
    for component in components {
        creation.step(&component)?;
    }
    Ok(creation.directory)
}

/// One component-by-component creation, holding the handle reached so far.
struct Creation {
    /// The capability on the directory reached so far.
    directory: Dir,
    /// Symbolic links followed across every component so far.
    ///
    /// The operating system counts every link in a path against one bound, so
    /// the count travels from component to component rather than restarting
    /// inside each resolved link target.
    traversals: usize,
}

impl Creation {
    /// Apply one component in order.
    ///
    /// A symbolic link is followed from the held capability, so a directory
    /// renamed and replaced during creation cannot redirect the link to
    /// another tree. A later `..` steps from the directory the link's target
    /// actually names.
    ///
    /// # Errors
    ///
    /// As [`create_dir_all`].
    fn step(&mut self, component: &OsStr) -> io::Result<()> {
        if component == OsStr::new("..") {
            return self.ascend();
        }
        if component == OsStr::new(".") {
            return Ok(());
        }
        if self.is_symlink(component)? {
            return self.follow(component);
        }
        self.directory = open_or_create(&self.directory, component)?;
        Ok(())
    }

    /// Whether `component` below the current directory is a symbolic link.
    ///
    /// # Errors
    ///
    /// Returns the read error when the entry cannot be examined.
    fn is_symlink(&self, component: &OsStr) -> io::Result<bool> {
        match self.directory.symlink_metadata(component) {
            Ok(metadata) => Ok(metadata.file_type().is_symlink()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Follow a symbolic link to the directory it names.
    ///
    /// The link is read through the held directory capability and its target
    /// is resolved from that same handle by the shared link-target resolver,
    /// so no replaceable logical path is reopened. The link and every link
    /// followed inside its target count against
    /// [`MAX_SYMLINK_TRAVERSALS`], matching the single bound the operating
    /// system applies to the whole path. A target that is not a directory keeps
    /// the operating system's refusal.
    ///
    /// # Errors
    ///
    /// Returns the loop error past [`MAX_SYMLINK_TRAVERSALS`], the resolution
    /// error for a dangling link, and [`io::ErrorKind::NotADirectory`] when the
    /// target is not a directory.
    fn follow(&mut self, component: &OsStr) -> io::Result<()> {
        self.traversals = self.traversals.saturating_add(1);
        if self.traversals > MAX_SYMLINK_TRAVERSALS {
            return Err(loop_error());
        }
        let target = self.directory.read_link_contents(component)?;
        let resolved =
            link_target::resolve_counting(&self.directory, &target, &mut self.traversals)?;
        match resolved {
            Target::Directory(directory) => {
                self.directory = directory;
                Ok(())
            }
            Target::Entry { .. } => Err(io::Error::from(io::ErrorKind::NotADirectory)),
        }
    }

    /// Apply a `..` from the held directory capability.
    ///
    /// The parent is opened relative to the handle the walk holds, so a
    /// rename and replacement of the logical path cannot redirect the step.
    /// At a volume root the parent is the root itself.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the parent cannot be opened.
    fn ascend(&mut self) -> io::Result<()> {
        self.directory = open_parent_dir(&self.directory)?;
        Ok(())
    }
}

/// Open `name` below `directory`, creating it first when it is absent.
///
/// # Errors
///
/// Returns the operating system's error when the entry exists but is not a
/// directory, or when creation and the reopen both fail.
fn open_or_create(directory: &Dir, name: &OsStr) -> io::Result<Dir> {
    match directory.open_dir(name) {
        Ok(child) => Ok(child),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match directory.create_dir(name) {
                Ok(()) => (),
                // Another creator won the race; the directory is what was
                // wanted.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error),
            }
            directory.open_dir(name)
        }
        Err(error) => Err(error),
    }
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
mod create_tests;
#[cfg(test)]
mod prop_tests;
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
