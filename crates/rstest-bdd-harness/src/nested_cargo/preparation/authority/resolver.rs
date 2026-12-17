//! The component-by-component path resolver behind [`canonical_path`].
//!
//! Split from the parent boundary module so the ambient-access surface and the
//! resolution algorithm stay separately readable; neither is small, and the
//! parent documents why the expansion exists at all. [`canonical_path`] is
//! re-exported there, so callers keep naming the boundary.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Component, Path, PathBuf},
};

use cap_std::fs::Dir;

#[cfg(windows)]
use super::open_parent;
use super::{MAX_SYMLINK_TRAVERSALS, open_dir};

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
    Resolver::new(path)?.resolve()
}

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
            Ok(spelling)
        }
        #[cfg(not(windows))]
        {
            Ok(self.resolved)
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
/// A trailing separator and (on Unix) a final `.` component ask the operating
/// system for a directory, and [`Path::components`] normalizes both away, so
/// the resolver records the requirement before taking the path apart. Windows
/// cancels a final `.` lexically, so there it imposes no requirement. On
/// Windows both separators count. A final `..` needs no record of its own: its
/// preceding component is opened while other components remain, which refuses
/// a file there with `NotADirectory` already. The input walk asks the same
/// question about a root before splitting it into a parent and a name, so a
/// root spelled `file/` or `file/.` keeps the refusal the operating system
/// applies.
pub(in crate::nested_cargo::preparation) fn requires_directory(path: &Path) -> bool {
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
    // Win32 resolves a final `.` lexically before the filesystem sees it, so
    // `file\.` names the file and canonicalize succeeds; Unix asks for a
    // directory and refuses it.
    if cfg!(windows) {
        return false;
    }
    // `None` here means the path is exactly `.`.
    bytes
        .len()
        .checked_sub(2)
        .is_none_or(|index| bytes.get(index).is_some_and(|byte| is_separator(*byte)))
}

/// Prefix `path` with the Windows verbatim marker when it carries a root.
///
/// A path that is already verbatim, or whose prefix is a device namespace, is
/// returned unchanged: those spellings are not the ones `canonicalize`
/// produces, but rewriting them would be a guess.
#[cfg(windows)]
fn verbatim_spelling(path: PathBuf) -> PathBuf {
    use std::path::Prefix;

    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let mut verbatim = match prefix.kind() {
        Prefix::VerbatimDisk(_) | Prefix::VerbatimUNC(..) => return path,
        Prefix::Disk(letter) => PathBuf::from(format!(r"\\?\{}:\", letter as char)),
        Prefix::UNC(server, share) => {
            let mut root = PathBuf::from(r"\\?\UNC");
            root.push(server);
            root.push(share);
            root
        }
        Prefix::Verbatim(_) | Prefix::DeviceNS(_) => return path,
    };
    for component in components {
        // The disk and UNC roots above already carry the separator that
        // follows the volume name.
        if !matches!(component, Component::RootDir) {
            verbatim.push(component.as_os_str());
        }
    }
    verbatim
}

/// Split `absolute` into its volume root and the components below it.
///
/// The root is what a capability can be opened on without naming any directory
/// above it: `/` on Unix, `C:\` or a UNC share root on Windows. `None` means
/// the path is not rooted, which [`std::path::absolute`] makes impossible for
/// the paths this function is given.
pub(in crate::nested_cargo::preparation) fn split_volume(
    absolute: &Path,
) -> Option<(PathBuf, Vec<OsString>)> {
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
pub(in crate::nested_cargo::preparation) fn loop_error() -> io::Error {
    io::Error::other("too many levels of symbolic links")
}

#[cfg(windows)]
mod windows;
#[cfg(all(test, windows))]
mod windows_tests;
