//! Component-by-component directory creation for the stamp directory.
//!
//! The preparation creates the stamp's directory before writing into it. A
//! capability cannot create the directory it is opened on, so this child of
//! `authority` walks the path's components in order beneath a volume
//! capability: every existing directory is opened, a missing component is
//! created through the handle that holds it, `..` opens the parent through
//! the held handle, and a symbolic link is read and resolved from that same
//! handle by [`link_target`]. The walk keeps `std::fs::create_dir_all`'s
//! outcomes and error kinds, including the single traversal bound carried
//! across components.

use std::{ffi::OsStr, io, path::Path};

use cap_std::fs::Dir;

use super::{
    MAX_SYMLINK_TRAVERSALS,
    exists_error,
    loop_error,
    not_a_directory,
    open_dir,
    open_parent_dir,
    split_volume,
};
use crate::nested_cargo::preparation::link_target::{self, Target};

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
/// Returns the operating system's error when the directory cannot be created
/// or opened, matching `std::fs::create_dir_all`'s refusal for the same path:
/// a file in an intermediate position is `NotADirectory`, a non-directory in
/// the final position is `AlreadyExists`, and a dangling or non-directory
/// symbolic link follows the baseline's refusal for its position.
pub(in crate::nested_cargo::preparation) fn create_dir_all(path: &Path) -> io::Result<Dir> {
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
        has_remainder: false,
        #[cfg(all(test, unix))]
        before_open: None,
        #[cfg(all(test, unix))]
        before_create: None,
    };
    let mut components = components.into_iter().peekable();
    while let Some(component) = components.next() {
        creation.has_remainder = components.peek().is_some();
        creation.step(&component)?;
    }
    Ok(creation.directory)
}

/// What creating a path means for the component being stepped.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    /// A named component with the path still continuing after it.
    Intermediate,
    /// The path's final named component, which creation must leave as a
    /// directory.
    Final,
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
    /// Whether another component follows the one being stepped.
    ///
    /// `std::fs::create_dir_all` creates each ancestor and then the path
    /// itself; a non-directory is `AlreadyExists` at the end of the path and
    /// `NotADirectory` while more components follow, so the walk records
    /// which position it is in.
    has_remainder: bool,
    /// A test-only hook run immediately before a missing component's first
    /// no-follow open, so a case can install a link after the absence check.
    #[cfg(all(test, unix))]
    before_open: Option<Box<dyn FnMut() -> io::Result<()>>>,
    /// A test-only hook run immediately before creating a missing component,
    /// so a case can let a link win the creation race.
    #[cfg(all(test, unix))]
    before_create: Option<Box<dyn FnMut() -> io::Result<()>>>,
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
        match component.to_str() {
            Some("..") => self.ascend(),
            Some(".") => Ok(()),
            _ => self.enter_named(component, self.position()),
        }
    }

    /// The position of the component being stepped.
    fn position(&self) -> Position {
        if self.has_remainder {
            Position::Intermediate
        } else {
            Position::Final
        }
    }

    /// Enter or create one named component, following it when it is a link.
    ///
    /// # Errors
    ///
    /// As [`create_dir_all`]. A non-directory entry keeps the baseline's
    /// refusal for its position.
    fn enter_named(&mut self, component: &OsStr, position: Position) -> io::Result<()> {
        if self.is_symlink(component)? {
            return self.follow(component, position);
        }
        match self.entry(component)? {
            Some(metadata) if metadata.is_dir() => {
                match open_dir_nofollow(&self.directory, component)? {
                    Some(child) => {
                        self.directory = child;
                        Ok(())
                    }
                    None => self.follow(component, position),
                }
            }
            Some(_) if position == Position::Intermediate => Err(not_a_directory()),
            Some(_) => Err(exists_error()),
            None => self.open_or_create(component, position),
        }
    }

    /// Open or create the component that was absent when classified.
    ///
    /// Both opens refuse to follow a link, so a link installed after the
    /// absence check or winning the creation race is discovered and followed
    /// through [`Creation::follow`], charging it to the shared traversal
    /// count instead of being entered by the kernel for free.
    ///
    /// # Errors
    ///
    /// As [`create_dir_all`].
    fn open_or_create(&mut self, component: &OsStr, position: Position) -> io::Result<()> {
        #[cfg(all(test, unix))]
        self.run_before_open()?;
        match open_dir_nofollow(&self.directory, component) {
            Ok(Some(child)) => {
                self.directory = child;
                Ok(())
            }
            Ok(None) => self.follow(component, position),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.create_and_reopen(component, position)
            }
            Err(error) => Err(error),
        }
    }

    /// Create the missing component and reopen it without following a link.
    ///
    /// # Errors
    ///
    /// As [`create_dir_all`].
    fn create_and_reopen(&mut self, component: &OsStr, position: Position) -> io::Result<()> {
        #[cfg(all(test, unix))]
        self.run_before_create()?;
        match self.directory.create_dir(component) {
            Ok(()) => (),
            // Another creator won the race; the directory is what was wanted,
            // and a link it left is discovered by the no-follow reopen.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error),
        }
        match open_dir_nofollow(&self.directory, component)? {
            Some(child) => {
                self.directory = child;
                Ok(())
            }
            None => self.follow(component, position),
        }
    }

    /// Run the test-only hook installed before a missing component's open.
    #[cfg(all(test, unix))]
    fn run_before_open(&mut self) -> io::Result<()> {
        if let Some(mut hook) = self.before_open.take() {
            hook()?;
        }
        Ok(())
    }

    /// Run the test-only hook installed before a missing component's creation.
    #[cfg(all(test, unix))]
    fn run_before_create(&mut self) -> io::Result<()> {
        if let Some(mut hook) = self.before_create.take() {
            hook()?;
        }
        Ok(())
    }

    /// The metadata of `component`, or `None` when it is absent.
    ///
    /// # Errors
    ///
    /// Returns the read error when the entry cannot be examined for a reason
    /// other than absence.
    fn entry(&self, component: &OsStr) -> io::Result<Option<cap_std::fs::Metadata>> {
        match self.directory.symlink_metadata(component) {
            Ok(metadata) => Ok(Some(metadata)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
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
    /// system applies to the whole path.
    ///
    /// The final component follows the baseline's `mkdir` semantics rather
    /// than the operating system's path resolution: `mkdir` does not follow the
    /// final link at all and reports `EEXIST` for any existing symlink, and
    /// `std::fs::create_dir_all` accepts that refusal only when `is_dir`
    /// follows the link to an existing directory. So a final link is a success
    /// exactly when it resolves to a directory; a dangling target, a file
    /// target, and a loop all report [`AlreadyExists`](io::ErrorKind::AlreadyExists),
    /// as the baseline does.
    ///
    /// # Errors
    ///
    /// For a final link, [`AlreadyExists`](io::ErrorKind::AlreadyExists) unless
    /// the target is an existing directory. For a link with a path continuing
    /// after it: the loop error past [`MAX_SYMLINK_TRAVERSALS`], the baseline's
    /// [`AlreadyExists`](io::ErrorKind::AlreadyExists) for a dangling link (the
    /// link entry itself exists, as `mkdir` on the ancestor reports), and
    /// `NotADirectory` when the target is a file.
    fn follow(&mut self, component: &OsStr, position: Position) -> io::Result<()> {
        self.traversals = self.traversals.saturating_add(1);
        let over_bound = self.traversals > MAX_SYMLINK_TRAVERSALS;
        if position == Position::Final {
            return self.follow_final(component, over_bound);
        }
        if over_bound {
            return Err(loop_error());
        }
        let target = self.directory.read_link_contents(component)?;
        match link_target::resolve_counting(&self.directory, &target, &mut self.traversals) {
            Ok(Target::Directory(directory)) => {
                self.directory = directory;
                Ok(())
            }
            Ok(Target::Entry { .. }) => Err(not_a_directory()),
            // The baseline runs `mkdir` on the link's own spelling first, which
            // reports `EEXIST` for the dangling link entry; resolving the target
            // through the capability reports the missing target as `NotFound`.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(exists_error()),
            Err(error) => Err(error),
        }
    }

    /// Classify a final symbolic-link component the way the baseline's
    /// `mkdir` followed by `is_dir` does.
    ///
    /// # Errors
    ///
    /// Returns [`AlreadyExists`](io::ErrorKind::AlreadyExists) unless the link
    /// resolves to an existing directory.
    fn follow_final(&mut self, component: &OsStr, over_bound: bool) -> io::Result<()> {
        if over_bound {
            return Err(exists_error());
        }
        // `mkdir` never reads the final link, so a link whose text cannot be
        // read is still the baseline's `AlreadyExists`, not the read error the
        // baseline never asks for.
        let Ok(target) = self.directory.read_link_contents(component) else {
            return Err(exists_error());
        };
        match link_target::resolve_counting(&self.directory, &target, &mut self.traversals) {
            Ok(Target::Directory(directory)) => {
                self.directory = directory;
                Ok(())
            }
            Ok(Target::Entry { .. }) | Err(_) => Err(exists_error()),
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

/// Open `name` without following a link, reporting a discovered link as
/// `None` so the caller can follow it through the shared resolver.
fn open_dir_nofollow(directory: &Dir, name: &OsStr) -> io::Result<Option<Dir>> {
    match super::open_dir_nofollow(directory, name) {
        Ok(child) => Ok(Some(child)),
        Err(error) => {
            let is_link = directory
                .symlink_metadata(name)
                .is_ok_and(|metadata| metadata.file_type().is_symlink());
            if is_link { Ok(None) } else { Err(error) }
        }
    }
}

#[cfg(all(test, unix))]
impl Creation {
    /// Start a creation walk at `directory` with no open hooks installed.
    pub(super) fn starting(directory: Dir) -> Self {
        Self {
            directory,
            traversals: 0,
            has_remainder: false,
            before_open: None,
            before_create: None,
        }
    }
}

#[cfg(all(test, unix))]
mod open_tests;
#[cfg(test)]
mod refusal_tests;
#[cfg(test)]
mod tests;
