//! Resolving a symbolic link target from the capability that listed the link.
//!
//! A relative link's target names a position relative to the directory holding
//! the link, so the directory handle that listed the link is the authority the
//! target lives under. Reading the link through that handle but resolving its
//! target by joining the directory's logical path would mix two trees wherever
//! the path was replaced after the handle was opened: the link's text would
//! come from the listed tree and its target from whatever now sits at the old
//! path. This module walks the target's components through handles instead —
//! `.` stays, `..` ascends with the operating system's handle-relative parent
//! open, and a normal component is examined and entered below the handle
//! reached so far — so a relative target is bound to the listed directory.
//!
//! The input hash and the fingerprint-record inspection share this resolver.
//! Both resolve a link from the capability that listed it, so a record
//! directory reached by a relative or escaping link is read through the same
//! handle-bound walk as a hashed input, and neither reopens a replaceable
//! logical path.
//!
//! A link whose target is rooted or absolute has no position relative to the
//! listing directory: its meaning is the path itself, which is what Cargo reads
//! at build time. Absolute targets are routed through the authority boundary
//! unchanged, exactly as the baseline resolved them. A relative chain that
//! reaches an absolute link re-anchors at that link's volume root for the same
//! reason. On Windows a target with a root and no drive prefix (`\foo`) is a
//! root-relative link: it is anchored at the root of the volume containing the
//! link, read from the open handle's own path rather than the process's drive,
//! both for a top-level target and for a link reached inside a chain. A target
//! with a drive prefix but no root (`C:foo`) is routed with the rooted forms
//! and expanded by [`std::path::absolute`], as the baseline resolved it.
//!
//! Every failure propagates as the operating system reports it. There is no
//! logical-path fallback when a handle operation fails: a target that cannot
//! be bound is refused rather than read from a possibly different tree.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Component, Path},
};

use cap_std::fs::{Dir, Metadata};

use super::authority;

/// What a link target resolves to, still bound to the handles that reached it.
pub(in crate::nested_cargo::preparation) enum Target {
    /// The target is a directory, open as a capability.
    Directory(Dir),
    /// The target is a non-directory entry, named below its open parent.
    ///
    /// The parent handle travels with the name so the caller's metadata and
    /// content read happen through the same directory the resolution reached.
    Entry {
        /// The capability on the directory holding the target.
        parent: Dir,
        /// The target's own name below `parent`.
        name: OsString,
    },
}

/// Resolve `target`, the raw contents of a link that `listing` holds.
///
/// `listing` is the capability on the directory that listed the link. A
/// relative target starts there, and a Windows root-relative target is anchored
/// at the volume root read from that handle. An absolute or prefix-carrying
/// target is resolved at the authority boundary because its position is its
/// own.
///
/// # Errors
///
/// Returns the read error when the target cannot be examined, the platform's
/// loop error when the chain traverses more than
/// [`authority::MAX_SYMLINK_TRAVERSALS`] links, [`io::ErrorKind::NotFound`]
/// when the target is missing or empty, and [`io::ErrorKind::NotADirectory`]
/// when the target is required to be a directory but is not one.
pub(in crate::nested_cargo::preparation) fn resolve(
    listing: &Dir,
    target: &Path,
) -> io::Result<Target> {
    let mut traversals = 0;
    resolve_counting(listing, target, &mut traversals)
}

/// Resolve `target` while carrying a link-traversal count across components.
///
/// The operating system counts every symbolic link in one path against a single
/// bound. A caller that resolves one path component at a time — stamp-directory
/// creation — passes its running count here, so links encountered inside this
/// target's chain continue from the links already followed instead of starting
/// a fresh bound.
///
/// # Errors
///
/// As [`resolve`], and returns the loop error once the running count exceeds
/// [`authority::MAX_SYMLINK_TRAVERSALS`].
pub(in crate::nested_cargo::preparation) fn resolve_counting(
    listing: &Dir,
    target: &Path,
    traversals: &mut usize,
) -> io::Result<Target> {
    if target.as_os_str().is_empty() {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    #[cfg(windows)]
    if is_root_relative(target) {
        return resolve_root_relative(listing, target, traversals);
    }
    if is_rooted(target) {
        return resolve_rooted(target, traversals);
    }
    // `requires_directory` is recorded before `Path::components` normalizes a
    // trailing separator or final `.` away, so `file/` stays a refusal.
    let wants_directory = authority::requires_directory(target);
    resolve_relative(listing.try_clone()?, target, wants_directory, traversals)
}

/// Whether `path` is a Windows root-relative path (`\foo`).
///
/// Windows distinguishes a path with a root and no drive prefix from an
/// absolute path (`C:\foo` or `\\server\share\foo`). Such a target is relative
/// to the volume containing the link, not to the process's current drive.
#[cfg(windows)]
fn is_root_relative(path: &Path) -> bool { path.has_root() && !path.is_absolute() }

/// Resolve a Windows root-relative target from `listing`'s volume root.
///
/// The volume root is read from the listing handle rather than from a logical
/// path, so the target follows the volume of the tree that was listed even if
/// that tree was renamed or replaced.
#[cfg(windows)]
fn resolve_root_relative(
    listing: &Dir,
    target: &Path,
    traversals: &mut usize,
) -> io::Result<Target> {
    let wants_directory = authority::requires_directory(target);
    let volume = authority::volume_root(listing)?;
    resolve_relative(
        authority::open_dir(&volume)?,
        target,
        wants_directory,
        traversals,
    )
}

/// Resolve an absolute or prefix-carrying target at the authority boundary.
///
/// The baseline resolved such a target with the operating system's own rules
/// and then opened it, and that position is the link's own meaning rather than
/// the listing directory's. The authority boundary owns that expansion.
fn resolve_rooted(target: &Path, traversals: &mut usize) -> io::Result<Target> {
    let resolved = authority::canonical_path_counting(target, traversals)?;
    match authority::open_dir(&resolved) {
        Ok(directory) => Ok(Target::Directory(directory)),
        Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
            let (parent, name) = authority::open_parent(&resolved)?;
            Ok(Target::Entry { parent, name })
        }
        Err(error) => Err(error),
    }
}

/// Walk a relative target's components below `current`.
///
/// The pending list is a stack held by [`RelativeWalk`]: the next component is
/// popped from its end, and a link target is pushed reversed so its first
/// component is visited first.
///
/// # Errors
///
/// As [`resolve`].
fn resolve_relative(
    current: Dir,
    target: &Path,
    wants_directory: bool,
    traversals: &mut usize,
) -> io::Result<Target> {
    RelativeWalk::new(current, target, wants_directory, traversals).resolve()
}

/// How one component left a [`RelativeWalk`].
enum Progress {
    /// The component was a step on the way to the target.
    Continue,
    /// The component is the target's final non-link entry, not yet classified.
    Final {
        /// The final component's name.
        component: OsString,
        /// Its metadata, taken through its parent handle, boxed so the enum's
        /// size stays near `Continue`'s rather than paying for `Metadata` on
        /// every intermediate step.
        metadata: Box<Metadata>,
    },
}

/// The pending components and handle reached so far while resolving a target.
///
/// Holding the state together keeps each step short and makes the loop in
/// [`RelativeWalk::resolve`] read as the whole algorithm: pop, step, and either
/// continue or classify the final entry.
struct RelativeWalk<'a> {
    /// The capability on the directory reached so far.
    current: Dir,
    /// Components still to visit, stored reversed.
    pending: Vec<OsString>,
    /// How many symbolic links have been traversed in the complete path.
    traversals: &'a mut usize,
    /// Whether a trailing separator or final `.` requires a directory.
    wants_directory: bool,
}

impl<'a> RelativeWalk<'a> {
    /// Start at `current` with `target`'s components pending.
    fn new(current: Dir, target: &Path, wants_directory: bool, traversals: &'a mut usize) -> Self {
        Self {
            current,
            pending: reversed_components(target),
            traversals,
            wants_directory,
        }
    }

    /// Resolve every pending component and classify the result.
    ///
    /// # Errors
    ///
    /// As [`resolve`].
    fn resolve(mut self) -> io::Result<Target> {
        while let Some(component) = self.pending.pop() {
            if let Progress::Final {
                component,
                metadata,
            } = self.step(component)?
            {
                return finish(self.current, &component, &metadata, self.wants_directory);
            }
        }
        // The target named only `.` and `..` components, which end on a
        // directory.
        Ok(Target::Directory(self.current))
    }

    /// Apply one component in order.
    ///
    /// # Errors
    ///
    /// As [`resolve`].
    fn step(&mut self, component: OsString) -> io::Result<Progress> {
        match component.to_str() {
            Some(".") => Ok(Progress::Continue),
            Some("..") => {
                self.current = authority::open_parent_dir(&self.current)?;
                Ok(Progress::Continue)
            }
            _ => self.visit(component),
        }
    }

    /// Examine a named component, following it when it is a symbolic link.
    ///
    /// # Errors
    ///
    /// As [`resolve`].
    fn visit(&mut self, component: OsString) -> io::Result<Progress> {
        let metadata = self.current.symlink_metadata(&component)?;
        if metadata.file_type().is_symlink() {
            self.follow(&component)?;
            return Ok(Progress::Continue);
        }
        if self.pending.is_empty() {
            return Ok(Progress::Final {
                component,
                metadata: Box::new(metadata),
            });
        }
        self.current = open_child(&self.current, &component)?;
        Ok(Progress::Continue)
    }

    /// Queue a symbolic link's target in place of the link.
    ///
    /// A rooted or prefix-carrying target re-anchors: an absolute target at
    /// its own volume root, and a Windows root-relative target at the root of
    /// the volume holding the handle that read the link. A relative target is
    /// queued as components below the current handle. Both forms preserve the
    /// operating system's meaning without reopening a logical path.
    ///
    /// # Errors
    ///
    /// Returns the read error when the link cannot be read, the loop error
    /// past [`authority::MAX_SYMLINK_TRAVERSALS`], and the volume error a
    /// target without an openable volume reports.
    fn follow(&mut self, component: &OsStr) -> io::Result<()> {
        *self.traversals = (*self.traversals).saturating_add(1);
        if *self.traversals > authority::MAX_SYMLINK_TRAVERSALS {
            return Err(authority::loop_error());
        }
        let link = self.current.read_link_contents(component)?;
        if self.pending.is_empty() {
            self.wants_directory |= authority::requires_directory(&link);
        }
        #[cfg(windows)]
        if is_root_relative(&link) {
            self.current = authority::open_dir(&authority::volume_root(&self.current)?)?;
            self.pending.extend(reversed_components(&link));
            return Ok(());
        }
        if is_rooted(&link) {
            let (root, rest) = reanchor(&link)?;
            self.current = root;
            self.pending.extend(rest);
        } else {
            self.pending.extend(reversed_components(&link));
        }
        Ok(())
    }
}

/// Classify the final non-symlink component of a relative target.
///
/// A directory is opened so the caller can walk it; anything else is returned
/// as an entry below its still-open parent for the caller to inspect. A
/// trailing separator or final `.` on a file is the operating system's
/// `NotADirectory` refusal.
///
/// # Errors
///
/// Returns the read error when the directory cannot be opened, and
/// [`io::ErrorKind::NotADirectory`] when a file was required to be a
/// directory.
fn finish(
    current: Dir,
    component: &OsStr,
    metadata: &Metadata,
    wants_directory: bool,
) -> io::Result<Target> {
    if metadata.is_dir() {
        return Ok(Target::Directory(current.open_dir(component)?));
    }
    if wants_directory {
        return Err(not_a_directory(component));
    }
    Ok(Target::Entry {
        parent: current,
        name: component.to_os_string(),
    })
}

/// Open `name` below `directory` as an intermediate path component.
///
/// # Errors
///
/// Returns the operating system's error when the component cannot be opened
/// as a directory. On Windows a missing descendant of a file is reported as
/// [`io::ErrorKind::NotFound`], matching `std::fs::canonicalize`, exactly as
/// the authority resolver maps it.
fn open_child(directory: &Dir, name: &OsStr) -> io::Result<Dir> {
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
fn reanchor(target: &Path) -> io::Result<(Dir, Vec<OsString>)> {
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
fn is_rooted(path: &Path) -> bool {
    path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_)))
}

/// `path`'s components reversed for the pending stack.
///
/// A root-relative target's root marker names the volume root the walk has
/// already anchored on, so it is not queued as a component name.
fn reversed_components(path: &Path) -> Vec<OsString> {
    path.components()
        .rev()
        .filter(|component| !matches!(component, Component::Prefix(_) | Component::RootDir))
        .map(|component| component.as_os_str().to_os_string())
        .collect()
}

/// The refusal a trailing separator on a non-directory reports.
fn not_a_directory(name: &OsStr) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotADirectory,
        format!("{} is not a directory", name.to_string_lossy()),
    )
}
