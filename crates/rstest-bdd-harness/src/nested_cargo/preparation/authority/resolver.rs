//! The component-by-component path resolver behind [`canonical_path`].
//!
//! Split from the parent boundary module so the ambient-access surface and the
//! resolution algorithm stay separately readable; neither is small, and the
//! parent documents why the expansion exists at all. [`canonical_path`] is
//! re-exported there, so callers keep naming the boundary.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;

#[cfg(windows)]
use super::open_parent;
use super::{MAX_SYMLINK_TRAVERSALS, open_dir};

mod paths;

#[cfg(windows)]
use paths::verbatim_spelling;
pub(in crate::nested_cargo::preparation) use paths::{
    exists_error,
    loop_error,
    not_a_directory,
    requires_directory,
    split_volume,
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
/// # Errors
///
/// Returns the read error when a component cannot be examined, and an error
/// saying too many links were followed when the path traverses more than
/// [`MAX_SYMLINK_TRAVERSALS`] of them. A missing path is
/// [`io::ErrorKind::NotFound`], as [`std::fs::canonicalize`] reports it.
pub(in crate::nested_cargo::preparation) fn canonical_path(path: &Path) -> io::Result<PathBuf> {
    let mut traversals = 0;
    canonical_path_counting(path, &mut traversals)
}

/// The traversal count of a link already read by the caller: the fresh budget
/// for resolving its target, so that 39 further links resolve and 40 loop.
pub(in crate::nested_cargo::preparation) fn link_traversed() -> usize { 1 }

/// Resolve `path` starting from `traversals` links already followed.
///
/// A creation walk resolves one link at a time, while the operating system
/// counts every link in the whole path against one bound; carrying the running
/// count lets an absolute link target continue from the links already
/// followed rather than resetting the bound at each component.
fn canonical_path_counting(path: &Path, traversals: &mut usize) -> io::Result<PathBuf> {
    Resolver::new(path, traversals)?.resolve()
}

/// Resolve `path` to its canonical location and report whether it named a
/// directory by its spelling.
///
/// The resolved path is [`canonical_path_counting`]'s answer. The flag says
/// the target, or a final link target in its chain, ended in a trailing
/// separator (or, on Unix, a final `.`), so a caller that resolves the
/// directory to a name below its parent must keep requiring a directory when
/// it opens that name. The flag is read after the whole chain has been walked,
/// because following a final link can set it. `traversals` is the caller's
/// running count of links already followed, the target's own link included.
pub(in crate::nested_cargo::preparation) fn canonical_path_requiring_directory(
    path: &Path,
    traversals: &mut usize,
) -> io::Result<(PathBuf, bool)> {
    let resolver = Resolver::new(path, traversals)?;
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
    /// The components still to resolve, stored so the walk pops from the end.
    pending: Vec<OsString>,
    /// How many symbolic links have been traversed so far.
    traversals: &'a mut usize,
    /// Whether the path or a final link target requires a directory.
    wants_directory: bool,
}

impl<'a> Resolver<'a> {
    /// Start resolving `path`.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::NotFound`] for an empty path, which
    /// [`std::path::absolute`] would otherwise turn into the process
    /// directory, and the operating system's error when the volume root
    /// cannot be opened.
    fn new(path: &Path, traversals: &'a mut usize) -> io::Result<Self> {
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
            pending,
            traversals,
            wants_directory,
        })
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
            self.directory = match self.directory.open_dir(component) {
                Ok(directory) => directory,
                // `std::fs::canonicalize` reports a missing descendant of a
                // file as absence on Windows, while opening that file as a
                // directory reports `NotADirectory`. Match the operating
                // system's kind; the failure is a refusal either way.
                #[cfg(windows)]
                Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
                    return Err(io::Error::new(io::ErrorKind::NotFound, error));
                }
                Err(error) => return Err(error),
            };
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
        *self.traversals = (*self.traversals).saturating_add(1);
        if *self.traversals > MAX_SYMLINK_TRAVERSALS {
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
            #[cfg(windows)]
            if target.has_root() {
                return self.reanchor_to_volume_root(&target);
            }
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

    /// Re-anchor the walk at the root of the volume holding the link.
    ///
    /// A Windows root-relative target (`\data\file`) names a path from the
    /// root of the volume containing the link, not from the process's drive.
    /// The root is read from the open directory handle the walk already holds,
    /// so no replaceable logical path is reopened to find it.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the volume root cannot be
    /// queried or opened.
    #[cfg(windows)]
    fn reanchor_to_volume_root(&mut self, target: &Path) -> io::Result<()> {
        let volume = volume_root(&self.directory)?;
        self.directory = open_dir(&volume)?;
        self.resolved = volume.clone();
        self.volume = volume;
        self.pending.extend(reversed_below_root(target));
        Ok(())
    }
}

/// `path`'s components without its root or prefix, reversed for the stack.
///
/// A root-relative target's marker names the volume root the walk has already
/// anchored on; queueing the marker as a component name would ask the
/// capability for a component that cannot exist below it.
#[cfg(windows)]
fn reversed_below_root(path: &Path) -> Vec<OsString> {
    use std::path::Component;

    path.components()
        .rev()
        .filter(|component| !matches!(component, Component::Prefix(_) | Component::RootDir))
        .map(|part| part.as_os_str().to_os_string())
        .collect()
}

/// The root of the volume holding `directory`, read from its open handle.
///
/// Windows root-relative symbolic-link targets (`\data\file`) resolve from the
/// root of the volume containing the link. The root comes from the directory
/// handle already held, never from a logical path a replacement could occupy.
///
/// # Errors
///
/// Returns the operating system's error when the handle's path cannot be
/// queried or has no volume root.
#[cfg(windows)]
pub(in crate::nested_cargo::preparation) fn volume_root(directory: &Dir) -> io::Result<PathBuf> {
    windows::volume_root(directory)
}

#[cfg(all(test, unix))]
mod requirement_tests;
#[cfg(windows)]
mod windows;
#[cfg(all(test, windows))]
mod windows_tests;
