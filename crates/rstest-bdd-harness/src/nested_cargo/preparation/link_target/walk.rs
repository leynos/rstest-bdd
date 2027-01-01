//! The relative-target walk of the link-target resolver.
//!
//! Split from the parent module so the resolver's public entry points and the
//! walk's component steps stay separately readable. The walk holds the handle
//! reached so far, the pending components, the shared traversal count and the
//! final classification policy; each step is a small method so no branch nest
//! decides the answer.
//

use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

use cap_std::fs::{Dir, Metadata};

#[cfg(windows)]
use super::parts::is_root_relative;
use super::{
    super::authority,
    Target,
    parts::{ends_with_dot, is_rooted, open_child, reanchor, reversed_components},
    policy::{DirectoryTarget, FinalPolicy},
};

/// Walk a relative target's components below `current`.
///
/// The pending list is a stack held by [`RelativeWalk`]: the next component is
/// popped from its end, and a link target is pushed reversed so its first
/// component is visited first.
///
/// # Errors
///
/// As [`resolve`].
pub(super) fn resolve_relative(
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
pub(super) struct RelativeWalk<'a> {
    /// The capability on the directory reached so far.
    current: Dir,
    /// Components still to visit, stored reversed.
    pending: Vec<OsString>,
    /// How many symbolic links have been traversed in the complete path.
    traversals: &'a mut usize,
    /// How the final component is classified.
    policy: FinalPolicy,
    /// A test-only hook run immediately before a classified component is
    /// opened. The open window cannot be scheduled deterministically from
    /// outside the walk, so a test installs this hook to substitute the
    /// component there. It is compiled out of library builds.
    #[cfg(test)]
    before_open: Option<Box<dyn FnMut() -> io::Result<()>>>,
}

impl<'a> RelativeWalk<'a> {
    /// Start at `current` with an already reversed component stack pending.
    pub(super) fn from_pending(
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
            #[cfg(test)]
            before_open: None,
        }
    }

    /// Run the test-only open hook, if a test installed one.
    #[cfg(test)]
    fn run_before_open(&mut self) -> io::Result<()> {
        if let Some(mut hook) = self.before_open.take() {
            hook()?;
        }
        Ok(())
    }

    /// Resolve every pending component and classify the result, with
    /// [`resolve`]'s errors.
    pub(super) fn resolve(mut self) -> io::Result<Target> {
        while let Some(component) = self.pending.pop() {
            if let Progress::Final {
                component,
                metadata,
            } = self.step(component)?
            {
                #[cfg(test)]
                self.run_before_open()?;
                return self.finish(&component, &metadata);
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
        #[cfg(test)]
        self.run_before_open()?;
        if let Some(child) = open_child(&self.current, &component)? {
            self.current = child;
            return Ok(Progress::Continue);
        }
        self.follow(&component)?;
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

/// Resolve `target` for an opened directory through a walk with a test-only
/// open hook.
#[cfg(all(test, unix))]
pub(in crate::nested_cargo::preparation) fn resolve_testing(
    current: Dir,
    target: &Path,
    traversals: &mut usize,
    hook: Box<dyn FnMut() -> io::Result<()>>,
) -> io::Result<Target> {
    let pending = reversed_components(target);
    let policy = FinalPolicy::for_target(target, DirectoryTarget::Opened);
    let mut walk = RelativeWalk::from_pending(current, pending, traversals, policy);
    walk.before_open = Some(hook);
    walk.resolve()
}

impl RelativeWalk<'_> {
    /// Classify the final non-symlink component of a relative target.
    ///
    /// A directory is opened so the caller can walk it, or named below its
    /// parent when the caller will read it itself; anything else is an entry
    /// below its still-open parent. A directory whose target ended in `.` is
    /// checked for search permission through its handle, as the operating
    /// system's path walk does. A trailing separator or final `.` on a file is
    /// `NotADirectory`.
    ///
    /// # Errors
    ///
    /// Returns the read error when the directory cannot be opened, and
    /// [`io::ErrorKind::NotADirectory`] when a file was required to be a
    /// directory.
    fn finish(self, component: &OsStr, metadata: &Metadata) -> io::Result<Target> {
        if metadata.is_dir() {
            return finish_directory(self.current, component, self.policy, self.traversals);
        }
        if self.policy.wants_directory {
            return Err(authority::not_a_directory());
        }
        Ok(named_entry(self.current, component))
    }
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
/// distinction. The directory is opened without following a link: a link
/// that replaced the classified directory in the open window is resolved as
/// a link with the caller's traversal count.
///
/// # Errors
///
/// Returns the read error when the directory cannot be opened or searched.
fn finish_directory(
    current: Dir,
    component: &OsStr,
    policy: FinalPolicy,
    traversals: &mut usize,
) -> io::Result<Target> {
    let Some(directory) = open_child(&current, component)? else {
        return follow_final_link(&current, component, policy, traversals);
    };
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

/// Resolve a link that replaced the classified final directory.
///
/// The refused no-follow open discovered the link; its own link is charged to
/// the traversal count and its target is resolved through the same walk, with
/// the directory requirement and final `.` carried exactly as a link at the
/// final component is.
fn follow_final_link(
    current: &Dir,
    component: &OsStr,
    policy: FinalPolicy,
    traversals: &mut usize,
) -> io::Result<Target> {
    // Start a walk with nothing pending so `follow` reads the link, charges
    // it, and re-anchors a rooted target at its own volume root exactly as a
    // link at the final component is handled. A rooted link resolved as a
    // relative target would lose its root and read from the current handle.
    let mut walk = RelativeWalk::from_pending(current.try_clone()?, Vec::new(), traversals, policy);
    walk.follow(component)?;
    walk.resolve()
}

/// Enforce a spelling's final `.` by searching the opened directory.
///
/// Opening a capability does not search the directory, so a readable but
/// non-searchable `locked` would be accepted for `locked/.` or a rooted target
/// ending in `.`. Asking the handle for `.`, without reopening a replaceable
/// name, requires search permission only and reports `EACCES` when search is
/// denied, as the path walk does. Windows cancels `.`.
#[cfg(unix)]
fn search_through(directory: &Dir) -> io::Result<()> { directory.metadata(".").map(drop) }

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
