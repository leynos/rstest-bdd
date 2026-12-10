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
    path::{Component, Path, PathBuf},
};

use cap_std::{
    ambient_authority,
    fs::{Dir, Metadata},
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

/// Resolve `path` into the identity the operating system gives it.
///
/// The result is absolute, with `.` and `..` collapsed and every symbolic link
/// resolved — the answer [`std::fs::canonicalize`] gives. It cannot be obtained
/// from [`Dir::canonicalize`]: that function refuses an absolute symbolic-link
/// target and any `..` climbing above the directory it is called on, and both
/// occur in the fixture trees this walk hashes. [`Dir::read_link`] refuses an
/// absolute target in the same way, so the raw contents are read with
/// [`Dir::read_link_contents`] and resolved here. The components are resolved
/// one at a time, holding a capability on the directory reached so far and
/// re-anchoring only when a link's target leaves it. A trailing separator or a
/// final `.` on the path or on a link's target is preserved as the requirement
/// that the final component be a directory, which `Path::components` would
/// otherwise normalize away.
///
/// # Errors
///
/// Returns the read error when a component cannot be examined, and an error
/// saying too many links were followed when the path traverses more than
/// [`MAX_SYMLINK_TRAVERSALS`] of them. A missing path is
/// [`io::ErrorKind::NotFound`], as [`std::fs::canonicalize`] reports it.
pub(super) fn canonical_path(path: &Path) -> io::Result<PathBuf> { Resolver::new(path)?.resolve() }

/// One path being resolved component by component.
///
/// The resolver holds a capability on the directory reached so far, the
/// components still to visit, and the volume root that capability hangs from.
/// Each step has its own method so no single branch nest decides the answer;
/// [`canonical_path`] above is the whole algorithm.
struct Resolver {
    /// The volume root the current `directory` was opened from.
    ///
    /// `..` at this path names the root itself. A link that re-anchors at
    /// another volume resets both fields together, so the guard never climbs
    /// above a root the resolver did not open.
    volume: PathBuf,
    /// The resolved prefix of the path.
    resolved: PathBuf,
    /// The capability on `resolved`.
    directory: Dir,
    /// The components still to resolve, stored so the walk pops from the end.
    pending: Vec<OsString>,
    /// How many symbolic links have been traversed so far.
    traversals: usize,
    /// Whether the path or a final link target requires a directory.
    wants_directory: bool,
}

impl Resolver {
    /// Start resolving `path`.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::NotFound`] for an empty path, which
    /// [`std::path::absolute`] would otherwise turn into the process
    /// directory, and the operating system's error when the volume root
    /// cannot be opened.
    fn new(path: &Path) -> io::Result<Self> {
        if path.as_os_str().is_empty() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        // `Path::components` normalizes a trailing separator and a final `.`
        // component away, but the operating system treats either as a
        // requirement that the final component be a directory. The
        // requirement is recorded before the path is taken apart and
        // re-applied to every link target that ends in one.
        let wants_directory = requires_directory(path);
        let absolute = std::path::absolute(path)?;
        let Some((volume, mut pending)) = split_volume(&absolute) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("path {} has no volume root", absolute.display()),
            ));
        };
        // The walk pops from the end, so the path's own components are stored
        // reversed; a link's target is pushed in reverse for the same reason.
        pending.reverse();
        let directory = open_dir(&volume)?;
        Ok(Self {
            resolved: volume.clone(),
            volume,
            directory,
            pending,
            traversals: 0,
            wants_directory,
        })
    }

    /// Resolve every remaining component and return the identity.
    ///
    /// # Errors
    ///
    /// As [`canonical_path`].
    fn resolve(mut self) -> io::Result<PathBuf> {
        while let Some(component) = self.pending.pop() {
            self.step(&component)?;
        }
        if self.wants_directory {
            // Opening the final component as a directory is what enforces the
            // trailing separator: a file here is `NotADirectory`, exactly as
            // the operating system reports `stat("file/")`.
            drop(open_dir(&self.resolved)?);
        }
        Ok(self.resolved)
    }

    /// Advance over one component.
    ///
    /// # Errors
    ///
    /// As [`canonical_path`].
    fn step(&mut self, component: &OsStr) -> io::Result<()> {
        match component.to_str() {
            Some(".") => Ok(()),
            Some("..") => self.ascend(),
            _ => self.descend(component),
        }
    }

    /// Apply a `..` by reopening the parent, unless this is the volume root.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the parent cannot be opened.
    fn ascend(&mut self) -> io::Result<()> {
        if self.resolved != self.volume {
            self.resolved.pop();
            self.directory = open_dir(&self.resolved)?;
        }
        Ok(())
    }

    /// Visit a named component, following it when it is a symbolic link.
    ///
    /// # Errors
    ///
    /// Returns the read error when the component cannot be examined.
    fn descend(&mut self, component: &OsStr) -> io::Result<()> {
        if self
            .directory
            .symlink_metadata(component)?
            .file_type()
            .is_symlink()
        {
            self.follow(component)
        } else {
            self.enter(component)
        }
    }

    /// Record a non-link component, opening it when more components follow.
    ///
    /// The final component is never opened: canonicalization answers for
    /// files as well as directories.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when a component followed by more
    /// cannot be opened as a directory.
    fn enter(&mut self, component: &OsStr) -> io::Result<()> {
        self.resolved.push(component);
        if !self.pending.is_empty() {
            self.directory = self.directory.open_dir(component)?;
        }
        Ok(())
    }

    /// Queue a symbolic link's target in place of the link.
    ///
    /// # Errors
    ///
    /// Returns the read error when the link cannot be read, the loop error
    /// past [`MAX_SYMLINK_TRAVERSALS`], and the volume error an absolute
    /// target without a root reports.
    fn follow(&mut self, component: &OsStr) -> io::Result<()> {
        self.traversals = self.traversals.saturating_add(1);
        if self.traversals > MAX_SYMLINK_TRAVERSALS {
            return Err(loop_error());
        }
        // `read_link` refuses an absolute target outright; the contents
        // accessor returns it so the resolver can decide whether to re-anchor
        // at another volume root.
        let target = self.directory.read_link_contents(component)?;
        if self.pending.is_empty() {
            self.wants_directory |= requires_directory(&target);
        }
        if target.is_absolute() {
            self.reanchor(&target)
        } else {
            self.pending.extend(
                target
                    .components()
                    .rev()
                    .map(|part| part.as_os_str().to_os_string()),
            );
            Ok(())
        }
    }

    /// Re-anchor the walk at an absolute link target's volume root.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidInput`] when the target has no volume
    /// root, and the operating system's error when that root cannot be
    /// opened.
    fn reanchor(&mut self, target: &Path) -> io::Result<()> {
        let Some((volume, rest)) = split_volume(target) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("symbolic link {} has no volume root", target.display()),
            ));
        };
        self.directory = open_dir(&volume)?;
        self.resolved = volume.clone();
        self.volume = volume;
        self.pending.extend(rest.into_iter().rev());
        Ok(())
    }
}

/// Whether `path` spells its final component in a way that requires a
/// directory.
///
/// A trailing separator and a final `.` component both ask the operating
/// system for a directory, and [`Path::components`] normalizes both away, so
/// the resolver records the requirement before taking the path apart. On
/// Windows both separators count. A final `..` needs no record of its own: its
/// preceding component is opened while other components remain, which refuses
/// a file there with `NotADirectory` already.
fn requires_directory(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    let is_separator = |byte: u8| byte == b'/' || (cfg!(windows) && byte == b'\\');
    let Some(&last) = bytes.last() else {
        return false;
    };
    if is_separator(last) {
        return true;
    }
    if last != b'.' {
        return false;
    }
    // `None` here means the path is exactly `.`.
    bytes
        .len()
        .checked_sub(2)
        .is_none_or(|index| bytes.get(index).is_some_and(|byte| is_separator(*byte)))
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
    let (parent, name) = open_parent(&target)?;
    parent.metadata(&name)
}

/// Split `absolute` into its volume root and the components below it.
///
/// The root is what a capability can be opened on without naming any directory
/// above it: `/` on Unix, `C:\` or a UNC share root on Windows. `None` means
/// the path is not rooted, which [`std::path::absolute`] makes impossible for
/// the paths this function is given.
fn split_volume(absolute: &Path) -> Option<(PathBuf, Vec<OsString>)> {
    let mut root = PathBuf::new();
    let mut rest = Vec::new();
    let mut components = absolute.components();
    for component in components.by_ref() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                root.push(component.as_os_str());
            }
            _ => {
                rest.push(component.as_os_str().to_os_string());
                rest.extend(components.map(|component| component.as_os_str().to_os_string()));
                break;
            }
        }
    }
    (!root.as_os_str().is_empty()).then_some((root, rest))
}

/// The error a path with too many symbolic links reports.
///
/// `io::ErrorKind::FilesystemLoop` would name this precisely, but it is still
/// unstable on the pinned toolchain, so the error carries the message and the
/// stable `Other` kind. Callers distinguish a loop from absence by kind only
/// where absence is `NotFound`, which this is not.
fn loop_error() -> io::Error { io::Error::other("too many levels of symbolic links") }

#[cfg(test)]
mod tests;
