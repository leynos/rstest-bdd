//! The component-by-component path resolver behind [`canonical_path`].
//!
//! Split from the parent boundary module so the ambient-access surface and the
//! resolution algorithm stay separately readable; neither is small, and the
//! parent documents why the expansion exists at all. [`canonical_path`] is
//! re-exported there, so callers keep naming the boundary.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;

#[cfg(windows)]
use super::open_parent;
use super::{MAX_CANONICALIZE_TRAVERSALS, MAX_SYMLINK_TRAVERSALS, open_dir};

mod paths;
mod resolved;
mod steps;

#[cfg(windows)]
use paths::verbatim_spelling;
pub(in crate::nested_cargo::preparation) use paths::{
    exists_error,
    loop_error,
    not_a_directory,
    requires_directory,
    split_volume,
};
pub(in crate::nested_cargo::preparation) use resolved::{
    ResolvedParent,
    resolve_dir_counting,
    resolve_parent_counting,
};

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
/// This mirrors `std::fs::canonicalize`, whose `realpath` baseline on macOS
/// permits one more link than the kernel lookup does; use [`super::lookup_path`] where
/// the baseline was a direct path lookup such as `std::fs::metadata`.
///
/// # Errors
///
/// Returns the read error when a component cannot be examined, and an error
/// saying too many links were followed when the path traverses more than
/// [`MAX_CANONICALIZE_TRAVERSALS`] of them. A missing path is
/// [`io::ErrorKind::NotFound`], as [`std::fs::canonicalize`] reports it.
pub(in crate::nested_cargo::preparation) fn canonical_path(path: &Path) -> io::Result<PathBuf> {
    let mut traversals = 0;
    canonical_path_counting(path, &mut traversals, MAX_CANONICALIZE_TRAVERSALS)
}

/// Resolve `path` starting from `traversals` links already followed.
///
/// A creation walk resolves one link at a time, while the operating system
/// counts every link in the whole path against one bound; carrying the running
/// count lets an absolute link target continue from the links already
/// followed rather than resetting the bound at each component.
pub(super) fn canonical_path_counting(
    path: &Path,
    traversals: &mut usize,
    limit: usize,
) -> io::Result<PathBuf> {
    Resolver::new(path, traversals, limit)?.resolve()
}

/// Resolve a link target to its canonical location and report whether the
/// target or a final link in its chain ended in a trailing separator (or, on
/// Unix, a final `.`). `traversals` carries the caller's running link count.
#[cfg(any(windows, test))]
pub(in crate::nested_cargo::preparation) fn canonical_path_requiring_directory(
    path: &Path,
    traversals: &mut usize,
) -> io::Result<(PathBuf, bool)> {
    let resolver = Resolver::new(path, traversals, MAX_CANONICALIZE_TRAVERSALS)?;
    let (canonical, requires_directory) = resolver.resolve_with_requirement()?;
    Ok((canonical, requires_directory))
}

/// One path being resolved component by component.
///
/// The resolver holds a capability on the directory reached so far, the
/// components still to visit, and the volume root that capability hangs from.
/// Each step has its own method so no single branch nest decides the answer;
/// [`canonical_path`] above is the whole algorithm.
struct Resolver<'a> {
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
    /// Whether to open the final resolved component as a directory.
    ///
    /// [`canonical_path`] answers for files as well as directories, so it
    /// leaves the final component unopened. A caller that wants the directory
    /// capability itself sets this, and the walk opens the final component so
    /// the returned handle is always on `resolved`.
    open_final: bool,
    /// Whether the final component is the directory the caller asked to open,
    /// rather than the last interior component of a longer path.
    ///
    /// A non-directory interior component is reported as absence on Windows,
    /// matching the baseline lookup of a descendant of a file, while the
    /// requested directory keeps the operating system's `NotADirectory`.
    requested_directory: bool,
    /// A test-only hook run immediately before a component is opened.
    ///
    /// The replacement race cannot be scheduled deterministically from
    /// outside the resolver, so a test installs this hook to substitute the
    /// component in the open window. It is compiled out of library builds.
    #[cfg(test)]
    before_open: Option<Box<dyn FnMut() -> io::Result<()>>>,
    /// The components still to resolve, stored so the walk pops from the end.
    pending: Vec<OsString>,
    /// How many symbolic links have been traversed so far.
    traversals: &'a mut usize,
    /// The most links this baseline follows before reporting the loop.
    limit: usize,
    /// Whether the path or a final link target requires a directory.
    wants_directory: bool,
}

impl<'a> Resolver<'a> {
    /// Start resolving `path` with a link bound of `limit`.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::NotFound`] for an empty path, which
    /// [`std::path::absolute`] would otherwise turn into the process
    /// directory, and the operating system's error when the volume root
    /// cannot be opened.
    fn new(path: &Path, traversals: &'a mut usize, limit: usize) -> io::Result<Self> {
        if path.as_os_str().is_empty() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        // `Path::components` normalizes a trailing separator and a final `.`
        // component away. On Unix the operating system treats either as a
        // requirement that the final component be a directory; on Windows a
        // trailing separator still refuses a file, while a final `.` is
        // cancelled lexically. The requirement is recorded before the path is
        // taken apart and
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
            open_final: false,
            requested_directory: false,
            #[cfg(test)]
            before_open: None,
            pending,
            traversals,
            limit,
            wants_directory,
        })
    }

    /// Start resolving `path` as the kernel's own lookup would.
    ///
    /// The bound is [`MAX_SYMLINK_TRAVERSALS`] rather than `realpath`'s, so a
    /// caller whose baseline was a direct path lookup such as
    /// `std::fs::metadata` keeps that baseline's link refusal.
    ///
    /// # Errors
    ///
    /// As [`Resolver::new`].
    pub(super) fn for_lookup(path: &Path, traversals: &'a mut usize) -> io::Result<Self> {
        Self::new(path, traversals, MAX_SYMLINK_TRAVERSALS)
    }

    /// Ask the walk to open the final component as the requested directory.
    pub(super) fn require_directory(mut self) -> Self {
        self.open_final = true;
        self.requested_directory = true;
        self
    }

    /// Resolve every remaining component and return the identity.
    ///
    /// # Errors
    ///
    /// As [`canonical_path`].
    fn resolve(self) -> io::Result<PathBuf> {
        let (canonical, _) = self.resolve_with_requirement()?;
        Ok(canonical)
    }

    /// Resolve every remaining component, reporting the directory requirement
    /// the whole walk established.
    ///
    /// The requirement is the one every visited spelling asked for: the
    /// original path and every final link target followed, so a link whose
    /// target ends in a separator is reported after its chain is walked. The
    /// walk sets the flag, and this returns it once every component has been
    /// visited.
    ///
    /// # Errors
    ///
    /// As [`canonical_path`].
    fn resolve_with_requirement(mut self) -> io::Result<(PathBuf, bool)> {
        while let Some(component) = self.pending.pop() {
            self.step(&component)?;
        }
        if self.wants_directory {
            // Opening the final component as a directory is what enforces the
            // trailing separator: a file here is `NotADirectory`, exactly as
            // the operating system reports `stat("file/")`.
            drop(open_dir(&self.resolved)?);
        }
        // Windows owns two spellings component arithmetic cannot reproduce —
        // the on-disk case and the long form of an 8.3 name — so the resolved
        // handle is handed to the operating system. Every other platform's
        // canonicalize returns the component spelling already computed.
        #[cfg(windows)]
        {
            // The walk's handle is the parent of an entered final component,
            // but a final `..` leaves it on the resolved directory itself.
            // Reopening the parent makes the handle the API receives always
            // name the entry's containing directory; a root has no parent and
            // is reported from its own handle by the fallback.
            let spelling = match open_parent(&self.resolved) {
                Ok((parent, _)) => windows::normalized_spelling(&parent, &self.resolved),
                Err(_) => windows::normalized_spelling(&self.directory, &self.resolved),
            };
            Ok((spelling, self.wants_directory))
        }
        #[cfg(not(windows))]
        {
            Ok((self.resolved, self.wants_directory))
        }
    }

    /// Resolve every remaining component, returning the handle on the
    /// resolved directory. The caller must have asked for
    /// [`require_directory`](Self::require_directory).
    ///
    /// # Errors
    ///
    /// As [`canonical_path`].
    pub(super) fn resolve_dir(mut self) -> io::Result<Dir> {
        while let Some(component) = self.pending.pop() {
            self.step(&component)?;
        }
        Ok(self.directory)
    }

    /// Resolve every remaining component, returning the handle on the
    /// containing directory with the final component's name.
    ///
    /// # Errors
    ///
    /// As [`canonical_path`]; [`io::ErrorKind::InvalidInput`] when the path
    /// has no component to name after `Path::components` and the volume split.
    pub(super) fn resolve_parent(mut self) -> io::Result<ResolvedParent> {
        // The pending list is stored reversed, so the path's final component
        // is its first element; removing it leaves the parent's components in
        // pop order.
        if self.pending.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("path {} has no final component", self.resolved.display()),
            ));
        }
        let name = self.pending.remove(0);
        // The remaining components name the parent directory itself, which
        // the caller needs as a capability rather than as an unopened final
        // component, so it is opened through the handle that reaches it.
        self.open_final = true;
        while let Some(component) = self.pending.pop() {
            self.step(&component)?;
        }
        Ok(ResolvedParent {
            directory: self.directory,
            name,
        })
    }
}

#[cfg(all(test, unix))]
mod open_tests;
#[cfg(all(test, unix))]
mod requirement_tests;
#[cfg(windows)]
mod windows;
#[cfg(all(test, windows))]
mod windows_tests;
#[cfg(windows)]
pub(in crate::nested_cargo::preparation) use windows::volume_root;
