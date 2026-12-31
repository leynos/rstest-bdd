//! Component-wise steps of the path resolver.
//!
//! Split from the parent module so the resolver's state machine stays in one
//! readable file. Each step holds the capability on the directory reached so
//! far and re-anchors only when a link's target leaves it; a `..` step asks
//! the operating system for the handle's own parent.

use std::{ffi::OsStr, io, path::Path};

#[cfg(windows)]
use super::volume_root;
use super::{
    super::{loop_error, open_dir, open_parent_dir, requires_directory, split_volume},
    Resolver,
};

impl Resolver<'_> {
    /// Advance over one component.
    ///
    /// # Errors
    ///
    /// As [`canonical_path`](super::canonical_path).
    pub(super) fn step(&mut self, component: &OsStr) -> io::Result<()> {
        match component.to_str() {
            Some(".") => Ok(()),
            Some("..") => self.ascend(),
            _ => self.descend(component),
        }
    }

    /// Apply a `..` from the handle on the current directory, unless this is
    /// the volume root.
    ///
    /// The operating system resolves `..` from the open handle, so the walked
    /// tree stays the one the capability reaches rather than a spelling that
    /// a rename or replacement could redirect.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the parent cannot be opened.
    pub(super) fn ascend(&mut self) -> io::Result<()> {
        if self.resolved != self.volume {
            self.resolved.pop();
            self.directory = open_parent_dir(&self.directory)?;
        }
        Ok(())
    }

    /// Visit a named component, following it when it is a symbolic link.
    ///
    /// # Errors
    ///
    /// Returns the read error when the component cannot be examined.
    pub(super) fn descend(&mut self, component: &OsStr) -> io::Result<()> {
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

    /// Record a non-link component, opening it when more components follow or
    /// the caller asked for the resolved directory capability.
    ///
    /// The final component is not opened for canonicalization, which answers
    /// for files as well as directories.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when a component followed by more
    /// cannot be opened as a directory.
    pub(super) fn enter(&mut self, component: &OsStr) -> io::Result<()> {
        self.resolved.push(component);
        if !self.pending.is_empty() || self.open_final {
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
    /// past this walk's link limit, and the volume error an absolute target
    /// without a root reports.
    pub(super) fn follow(&mut self, component: &OsStr) -> io::Result<()> {
        *self.traversals = (*self.traversals).saturating_add(1);
        if *self.traversals > self.limit {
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
    pub(super) fn reanchor(&mut self, target: &Path) -> io::Result<()> {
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
    pub(super) fn reanchor_to_volume_root(&mut self, target: &Path) -> io::Result<()> {
        let volume = volume_root(&self.directory)?;
        self.directory = open_dir(&volume)?;
        self.resolved = volume.clone();
        self.volume = volume;
        self.pending
            .extend(super::windows::reversed_below_root(target));
        Ok(())
    }
}
