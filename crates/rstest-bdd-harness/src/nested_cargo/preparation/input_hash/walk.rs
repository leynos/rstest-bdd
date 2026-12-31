//! The sorted, capability-scoped walk behind [`input_hash`](super::input_hash).
//!
//! Split from the parent module so the public function and the rules it
//! documents stay in one readable file while the mechanism — one capability per
//! directory reached, one entry hash at a time — lives here. The walk follows a
//! symbolic link out of the directory holding it through the shared
//! [`link_target`](super::super::link_target) resolver: a relative target is
//! bound to the listing capability, a Windows root-relative target to the
//! volume root read from that handle, and an absolute target through the
//! authority boundary on Windows and the same handle walk on Unix.

use std::{
    collections::hash_map::DefaultHasher,
    ffi::OsString,
    hash::{Hash as _, Hasher},
    io,
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;

mod entry;
mod open;

use entry::hash_entry;
use open::open_entry;

use super::{
    super::{
        authority::{self, DirectoryIdentity},
        stamp::STAMP_VERSION,
    },
    markers::{CYCLE_MARKER, DIRECTORY_END, is_build_output, is_cache_entry},
};

/// Hash every entry beneath `roots`, in the order the caller gave them.
///
/// The digest starts from the stamp's version marker, so a stamp written by an
/// earlier grammar cannot match one written now.
///
/// # Errors
///
/// Returns the read error when a named input or one of its files cannot be
/// read.
pub(super) fn hash_roots(roots: &[PathBuf]) -> io::Result<String> {
    let mut hasher = DefaultHasher::new();
    STAMP_VERSION.hash(&mut hasher);
    {
        let mut ancestors = Vec::new();
        let mut walk = Walk::new(&mut hasher, &mut ancestors);
        for root in roots {
            let (parent, name, traversals) = open_entry(root)?;
            let entry = Entry {
                parent: &parent,
                name,
                path: root,
                traversals,
            };
            hash_entry(&entry, &mut walk)?;
        }
    }
    Ok(format!("{:016x}", hasher.finish()))
}

/// The digest under construction and the directories currently being walked.
///
/// The hasher and the ancestor stack always travel together, and grouping them
/// keeps every per-entry function within the repository's argument limit while
/// making the stack's role explicit: it grows for exactly the duration of one
/// directory's listing.
pub(in crate::nested_cargo::preparation) struct Walk<'a, H: Hasher> {
    /// The digest every entry feeds.
    pub(super) hasher: &'a mut H,
    /// The handle identities of the directories being walked, outermost
    /// first; a link back into one of them is cut rather than followed.
    pub(super) ancestors: &'a mut Vec<DirectoryIdentity>,
    /// Links already followed when the directory being walked was reached.
    ///
    /// Every child entry of that directory continues from the same count, so
    /// the count belongs to the walk of this directory rather than to each
    /// entry's signature.
    traversals: usize,
    /// A test-only hook run immediately before a classified entry is opened.
    ///
    /// The replacement race is scheduled from a test through this hook, so a
    /// case can substitute a link in the open or read window. It is compiled
    /// out of library builds.
    #[cfg(test)]
    before_entry_open: Option<Box<dyn FnMut() -> io::Result<()>>>,
}

/// One entry, named below the directory capability that holds it.
///
/// Every read goes through `parent`. `path` is the logical path the caller
/// named and is never opened: it is hashed as provenance and reported in
/// diagnostics, which is what keeps a relative root and an absolute one
/// distinguishable exactly as they were.
pub(super) struct Entry<'a> {
    /// The capability on the directory holding the entry.
    pub(super) parent: &'a Dir,
    /// The entry's own name below `parent`.
    pub(super) name: OsString,
    /// The path the entry was reached by.
    pub(super) path: &'a Path,
    /// Links already followed when the entry's parent was resolved.
    ///
    /// The baseline looked a named root up as one path, so an ancestor's
    /// links and the entry's own link share one budget; carrying the count
    /// keeps that accounting without reopening the parent by name.
    pub(super) traversals: usize,
}

impl<'a, H: Hasher> Walk<'a, H> {
    /// Borrow `hasher` and `ancestors` for one walk from the root, which has
    /// followed no links yet.
    pub(in crate::nested_cargo::preparation) fn new(
        hasher: &'a mut H,
        ancestors: &'a mut Vec<DirectoryIdentity>,
    ) -> Self {
        Self {
            hasher,
            ancestors,
            traversals: 0,
            #[cfg(test)]
            before_entry_open: None,
        }
    }

    /// Install the test-only hook run before a classified entry is opened.
    ///
    /// The replacement race is scheduled from a test through this hook, so a
    /// case can substitute a link in the open or read window.
    #[cfg(all(test, unix))]
    pub(super) fn set_before_entry_open(&mut self, hook: Box<dyn FnMut() -> io::Result<()>>) {
        self.before_entry_open = Some(hook);
    }

    /// Take the test-only entry-open hook, if a test installed one.
    #[cfg(test)]
    pub(super) fn take_before_entry_open(&mut self) -> Option<Box<dyn FnMut() -> io::Result<()>>> {
        self.before_entry_open.take()
    }

    /// Borrow the same walk for one directory reached after `traversals`
    /// links, without disturbing the ancestor stack.
    fn within(&mut self, traversals: usize) -> Walk<'_, H> {
        Walk {
            hasher: &mut *self.hasher,
            ancestors: &mut *self.ancestors,
            traversals,
            #[cfg(test)]
            before_entry_open: None,
        }
    }
}

/// Walk `directory` in sorted order, hashing each entry.
///
/// The directory's handle identity is pushed for the duration of the walk so
/// a link back into it is recognized. Identity happens on the handle only —
/// the names hashed stay as the tree gives them, so the hash keeps depending
/// on the checkout rather than on where it is mounted.
///
/// The identity comes from [`authority::directory_identity`], which reads the
/// operating system's device and inode (or volume and file index) from the
/// directory's own handle. `Dir::canonicalize` refuses an absolute link target
/// and any `..` above its own root, and a fixture tree may contain both, and a
/// logical path could name a replacement directory. The directory itself is
/// already an open capability, so no step here opens it by name.
pub(super) fn hash_directory<H: Hasher>(
    directory: &Dir,
    logical: &Path,
    walk: &mut Walk<'_, H>,
    traversals: usize,
) -> io::Result<()> {
    let identity = authority::directory_identity(directory, logical)?;
    if walk.ancestors.contains(&identity) {
        CYCLE_MARKER.hash(walk.hasher);
        return Ok(());
    }
    walk.ancestors.push(identity);
    let names: Vec<OsString> = directory
        .entries()?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<_>>()?;
    let mut inside = walk.within(traversals);
    let outcome = hash_names(directory, logical, names, &mut inside);
    walk.ancestors.pop();
    outcome
}

/// Hash one directory's `names` in sorted order, skipping build output.
///
/// `read_dir` order is the filesystem's, not a property of the tree: on ext4
/// it is a hash of the names, so the same tree lists in the same order on
/// every machine but a *different* order than a name-sorted walk would
/// produce. Feeding that order to the hasher would make the stamp depend on
/// where the fixture was built. Separating the sort from the traversal lets a
/// test supply a known-unsorted sequence, which no sequence of file creations
/// on a real filesystem can force; the child test module is the only caller
/// that does so, reaching it through the `#[cfg(test)]` re-export.
pub(in crate::nested_cargo::preparation) fn hash_names<H: Hasher>(
    directory: &Dir,
    logical: &Path,
    mut names: Vec<OsString>,
    walk: &mut Walk<'_, H>,
) -> io::Result<()> {
    names.sort();
    for name in names {
        let path = logical.join(&name);
        hash_named(directory, name, &path, walk)?;
    }
    // Emitted after every entry, not before the next one: an empty directory
    // and a directory whose last entry was a file both end here, which is what
    // makes the marker name a *close* rather than a sibling boundary. The
    // producing caller hashes the directory's own name first, so the pair
    // `name` + `directory-end` brackets exactly one listing.
    DIRECTORY_END.hash(walk.hasher);
    Ok(())
}

/// Hash one entry's name and then the entry itself.
///
/// The name is hashed for every kind before its body, and a file's name is
/// hashed a second time by [`hash_entry`]. Both have always been part of the
/// digest, so the stamp text is unchanged by the capability conversion.
fn hash_named<H: Hasher>(
    directory: &Dir,
    name: OsString,
    path: &Path,
    walk: &mut Walk<'_, H>,
) -> io::Result<()> {
    {
        let text = name.to_string_lossy();
        if is_build_output(&text) {
            return Ok(());
        }
        if is_cache_entry(directory, &name)? {
            // Skipped before its name is hashed, because absence and presence
            // of Cargo's target tree must compose the same hash.
            return Ok(());
        }
        text.hash(walk.hasher);
    }
    let entry = Entry {
        parent: directory,
        name,
        path,
        traversals: walk.traversals,
    };
    hash_entry(&entry, walk)
}

/// Hash `entries` in sorted order, skipping build output.
///
/// Visible to the child test module, which is the only caller that supplies a
/// sequence rather than letting the walk list a directory, so a release build
/// does not carry it.
///
/// # Errors
///
/// Returns the read error for any entry that cannot be opened or hashed.
#[cfg(test)]
pub(in crate::nested_cargo::preparation) fn hash_sorted<H: Hasher>(
    mut entries: Vec<PathBuf>,
    hasher: &mut H,
    ancestors: &mut Vec<DirectoryIdentity>,
) -> io::Result<()> {
    entries.sort();
    let mut walk = Walk::new(hasher, ancestors);
    for path in entries {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if is_build_output(&name) {
            continue;
        }
        // Each entry is opened through its own containing directory, because
        // the sequence a test supplies need not lie under one root.
        let (parent, entry_name, traversals) = open_entry(&path)?;
        if is_cache_entry(&parent, &entry_name)? {
            // Skipped before its name is hashed, because absence and presence
            // of Cargo's target tree must compose the same hash.
            continue;
        }
        name.hash(walk.hasher);
        let entry = Entry {
            parent: &parent,
            name: entry_name,
            path: &path,
            traversals,
        };
        hash_entry(&entry, &mut walk)?;
    }
    // Emitted after every entry, not before the next one: an empty directory
    // and a directory whose last entry was a file both end here, which is what
    // makes the marker name a *close* rather than a sibling boundary. The
    // producing caller hashes the directory's own name first, so the pair
    // `name` + `directory-end` brackets exactly one listing.
    DIRECTORY_END.hash(walk.hasher);
    Ok(())
}
