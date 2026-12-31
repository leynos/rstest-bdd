//! Resolving a symbolic link target from the capability that listed the link.
//!
//! A relative link's target names a position relative to the directory holding
//! the link, so the handle that listed the link is the authority the target
//! lives under. Reading the link through that handle while resolving its
//! target from the directory's logical path would mix two trees wherever the
//! path was replaced after the handle was opened: the link's text would come
//! from the listed tree and its target from whatever now sits at the old
//! path. This module walks the target's components through handles instead —
//! `.` stays, `..` ascends with the handle-relative parent open, and a normal
//! component is examined and entered below the handle reached so far.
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
//! Every failure propagates as the operating system reports it; there is no
//! logical-path fallback, so a target that cannot be bound is refused rather
//! than read from a possibly different tree.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

use cap_std::fs::{Dir, Metadata};

use super::authority;

mod parts;
mod policy;

use parts::{ends_with_dot, is_rooted, open_child, reanchor, resolve_rooted, reversed_components};
#[cfg(windows)]
use parts::{is_root_relative, resolve_root_relative};
use policy::{DirectoryTarget, FinalPolicy};

/// What a link target resolves to, still bound to the handles that reached it.
pub(in crate::nested_cargo::preparation) enum Target {
    /// The target is a directory, open as a capability.
    Directory(Dir),
    /// The target is an entry, named below its open parent.
    ///
    /// The parent handle travels with the name so the caller's metadata and
    /// content read happen through the same directory the resolution reached.
    /// `requires_directory` is set when the target was spelled with a
    /// trailing separator: a caller reading the entry must keep requiring a
    /// directory rather than accept a regular file that replaced it.
    Entry {
        /// The capability on the directory holding the target.
        parent: Dir,
        /// The target's own name below `parent`.
        name: OsString,
        /// Whether the target was required by its spelling to be a directory.
        requires_directory: bool,
    },
}

/// Resolve `target`, the raw contents of a link that `listing` holds.
///
/// `listing` is the capability on the directory that listed the link. A
/// relative target starts there, and a Windows root-relative target is anchored
/// at the volume root read from that handle. An absolute or prefix-carrying
/// target has its own position and goes through the authority boundary.
///
/// # Errors
///
/// Returns the read error when the target cannot be examined, the platform's
/// loop error when the chain traverses more than
/// [`authority::MAX_SYMLINK_TRAVERSALS`] links, [`io::ErrorKind::NotFound`]
/// when the target is missing or empty, and [`io::ErrorKind::NotADirectory`]
/// when a directory was required. The link holding `target` counts as the
/// first traversal, so 39 further links resolve and 40 report the loop error.
pub(in crate::nested_cargo::preparation) fn resolve(
    listing: &Dir,
    target: &Path,
) -> io::Result<Target> {
    resolve_fresh(listing, target, DirectoryTarget::Opened)
}

/// Resolve `target` on a fresh budget whose first link is the caller-read one.
fn resolve_fresh(
    listing: &Dir,
    target: &Path,
    directory_target: DirectoryTarget,
) -> io::Result<Target> {
    let mut traversals = authority::link_traversed();
    resolve_with(listing, target, &mut traversals, directory_target)
}

/// Resolve `target` while carrying a link-traversal count across components.
///
/// The operating system counts every link in one path against a single bound.
/// A caller resolving one component at a time, such as stamp-directory
/// creation, passes its own count; accounting for the link holding `target` is
/// the caller's responsibility. Errors are [`resolve`]'s.
pub(in crate::nested_cargo::preparation) fn resolve_counting(
    listing: &Dir,
    target: &Path,
    traversals: &mut usize,
) -> io::Result<Target> {
    resolve_with(listing, target, traversals, DirectoryTarget::Opened)
}

/// Resolve `target` and return a directory as the entry below its parent.
///
/// A caller that reads the target as a file must not have the resolver open a
/// directory with a search-only capability: Linux opens a directory
/// capability with `O_PATH`, which needs no permission on the directory
/// itself, while `std::fs::read_to_string` opens it for reading and reports
/// `EACCES` for an unreadable directory and `EISDIR` for a readable one,
/// including one whose mode denies search. Returning the parent handle and
/// name lets the caller open the entry with the baseline's read access; a
/// target ending in `.` stays an opened handle. A spelling that required a
/// directory keeps that requirement in the entry's `requires_directory`.
///
/// # Errors
///
/// As [`resolve`], counting the link holding `target` as its first traversal.
pub(in crate::nested_cargo::preparation) fn resolve_named(
    listing: &Dir,
    target: &Path,
) -> io::Result<Target> {
    resolve_fresh(listing, target, DirectoryTarget::Named)
}

/// Resolve `target`, opening a final directory or naming it below its parent.
fn resolve_with(
    listing: &Dir,
    target: &Path,
    traversals: &mut usize,
    directory_target: DirectoryTarget,
) -> io::Result<Target> {
    if target.as_os_str().is_empty() {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    #[cfg(windows)]
    if is_root_relative(target) {
        return resolve_root_relative(listing, target, traversals, directory_target);
    }
    if is_rooted(target) {
        return resolve_rooted(target, traversals, directory_target);
    }
    let policy = FinalPolicy::for_target(target, directory_target);
    resolve_relative(listing.try_clone()?, target, traversals, policy)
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
    traversals: &mut usize,
    policy: FinalPolicy,
) -> io::Result<Target> {
    let pending = reversed_components(target);
    RelativeWalk::from_pending(current, pending, traversals, policy).resolve()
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
    /// How the final component is classified.
    policy: FinalPolicy,
}

impl<'a> RelativeWalk<'a> {
    /// Start at `current` with an already reversed component stack pending.
    fn from_pending(
        current: Dir,
        pending: Vec<OsString>,
        traversals: &'a mut usize,
        policy: FinalPolicy,
    ) -> Self {
        Self {
            current,
            pending,
            traversals,
            policy,
        }
    }

    /// Resolve every pending component and classify the result, with
    /// [`resolve`]'s errors.
    fn resolve(mut self) -> io::Result<Target> {
        while let Some(component) = self.pending.pop() {
            if let Progress::Final {
                component,
                metadata,
            } = self.step(component)?
            {
                return finish(self.current, &component, &metadata, self.policy);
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
    /// A rooted or prefix-carrying target re-anchors at its own volume root,
    /// or on Windows at the volume holding the handle that read the link; a
    /// relative target is queued below the current handle. Neither reopens a
    /// logical path.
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
            self.policy.wants_directory |= authority::requires_directory(&link);
            self.policy.ends_with_dot |= ends_with_dot(&link);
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
/// A directory is opened so the caller can walk it, or named below its parent
/// when the caller will read it itself; anything else is an entry below its
/// still-open parent. A directory whose target ended in `.` is checked for
/// search permission through its handle, as the operating system's path walk
/// does. A trailing separator or final `.` on a file is `NotADirectory`.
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
    policy: FinalPolicy,
) -> io::Result<Target> {
    if metadata.is_dir() {
        return finish_directory(current, component, policy);
    }
    if policy.wants_directory {
        return Err(authority::not_a_directory());
    }
    Ok(named_entry(current, component))
}

/// Answer a resolved final directory in the form the caller asked for.
///
/// An opened directory is returned as a capability the caller can walk. A
/// named directory is returned as its name below `current`, except when the
/// target ended in `.`: the read must come from the directory that was
/// checked, so the `.` read keeps its search permission and stops a
/// replacement file from being read as the target. A trailing separator
/// returns the name below the parent with the directory still required, so
/// `stamp/file.rs` reads it with the baseline's `EISDIR`/`EACCES`
/// distinction.
///
/// # Errors
///
/// Returns the read error when the directory cannot be opened or searched.
fn finish_directory(current: Dir, component: &OsStr, policy: FinalPolicy) -> io::Result<Target> {
    let directory = current.open_dir(component)?;
    if policy.ends_with_dot {
        search_through(&directory)?;
    }
    if matches!(policy.directory_target, DirectoryTarget::Opened) || policy.ends_with_dot {
        return Ok(Target::Directory(directory));
    }
    Ok(Target::Entry {
        parent: current,
        name: component.to_os_string(),
        requires_directory: policy.wants_directory,
    })
}

/// Enforce a spelling's final `.` by searching the opened directory.
///
/// Opening a capability does not search the directory, so a readable but
/// non-searchable `locked` would be accepted for `locked/.` or a rooted target
/// ending in `.`. Listing through the handle searches it without reopening a
/// replaceable name and reports `EACCES` when search is denied, as the path
/// walk does. Windows cancels `.`; errors are the operating system's.
#[cfg(unix)]
fn search_through(directory: &Dir) -> io::Result<()> { directory.entries().map(drop) }

/// Windows performs no search check for a final `.`, which it cancels.
#[cfg(not(unix))]
fn search_through(_directory: &Dir) -> io::Result<()> { Ok(()) }

/// Name a non-opened final component below its still-open parent.
fn named_entry(parent: Dir, component: &OsStr) -> Target {
    Target::Entry {
        parent,
        name: component.to_os_string(),
        requires_directory: false,
    }
}
