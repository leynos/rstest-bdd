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

mod open;

use open::open_entry;

use super::{
    super::{
        authority::{self, DirectoryIdentity},
        link_target::{self, Target},
        stamp::STAMP_VERSION,
    },
    markers::{
        CYCLE_MARKER,
        DIRECTORY_END,
        KIND_DIRECTORY,
        KIND_FILE,
        KIND_OTHER,
        KIND_SYMLINK,
        PROVENANCE_KIND,
        is_build_output,
    },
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
    hasher: &'a mut H,
    /// The handle identities of the directories being walked, outermost
    /// first; a link back into one of them is cut rather than followed.
    ancestors: &'a mut Vec<DirectoryIdentity>,
    /// Links already followed when the directory being walked was reached.
    ///
    /// Every child entry of that directory continues from the same count, so
    /// the count belongs to the walk of this directory rather than to each
    /// entry's signature.
    traversals: usize,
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
        }
    }

    /// Borrow the same walk for one directory reached after `traversals`
    /// links, without disturbing the ancestor stack.
    fn within(&mut self, traversals: usize) -> Walk<'_, H> {
        Walk {
            hasher: &mut *self.hasher,
            ancestors: &mut *self.ancestors,
            traversals,
        }
    }
}

/// One entry, named below the directory capability that holds it.
///
/// Every read goes through `parent`. `path` is the logical path the caller
/// named and is never opened: it is hashed as provenance and reported in
/// diagnostics, which is what keeps a relative root and an absolute one
/// distinguishable exactly as they were.
struct Entry<'a> {
    /// The capability on the directory holding the entry.
    parent: &'a Dir,
    /// The entry's own name below `parent`.
    name: OsString,
    /// The path the entry was reached by.
    path: &'a Path,
    /// Links already followed when the entry's parent was resolved.
    ///
    /// The baseline looked a named root up as one path, so an ancestor's
    /// links and the entry's own link share one budget; carrying the count
    /// keeps that accounting without reopening the parent by name.
    traversals: usize,
}

/// Feed one file or directory tree into the digest.
fn hash_entry<H: Hasher>(entry: &Entry<'_>, walk: &mut Walk<'_, H>) -> io::Result<()> {
    let metadata = entry.parent.symlink_metadata(&entry.name)?;
    // The kind is recorded before anything the entry contributes, so the same
    // name cannot mean two different things in two trees.
    if metadata.file_type().is_symlink() {
        KIND_SYMLINK.hash(walk.hasher);
        return hash_symlink(entry, walk);
    }
    if metadata.is_file() {
        KIND_FILE.hash(walk.hasher);
        entry.name.to_string_lossy().hash(walk.hasher);
        // A *named* root also contributes its full path, because two files
        // with the same name and the same bytes can still mean different
        // things. Cargo configuration is the case that matters: a
        // `build.rustc = "tools/rustc"` resolves relative to the configuration
        // file's own directory, so relocating an identical `/work/.cargo/
        // config.toml` to `/.cargo/config.toml` selects a different compiler
        // while leaving the name and the bytes unchanged. A stamp that hashed
        // only those two would survive the move and admit a timed build that
        // recompiles the graph.
        //
        // Roots handed in from a fixture tree are already covered by their
        // relative name, and their absolute path is deliberately *not* hashed:
        // the hash has to be reproducible from the checkout, so a stamp must
        // not depend on where the checkout lives. Only a root the caller named
        // explicitly is recorded, and callers name configuration files by
        // absolute path precisely because where they live is what gives them
        // meaning.
        if walk.ancestors.is_empty() {
            PROVENANCE_KIND.hash(walk.hasher);
            entry.path.to_string_lossy().hash(walk.hasher);
        }
        let contents = entry.parent.read(&entry.name)?;
        contents.hash(walk.hasher);
        return Ok(());
    }
    if !metadata.is_dir() {
        // A socket or a pipe: nothing a fixture build reads, but its arrival
        // beside an input is still a change to the tree.
        KIND_OTHER.hash(walk.hasher);
        return Ok(());
    }
    KIND_DIRECTORY.hash(walk.hasher);
    // The entry was a real directory, so it lies below the capability that
    // named it and can be entered without leaving it. A real directory is not
    // a link, so the ancestor budget passes through unchanged.
    let directory = entry.parent.open_dir(&entry.name)?;
    hash_directory(&directory, entry.path, walk, entry.traversals)
}

/// Hash a symbolic link as the target Cargo would read through it.
///
/// [`std::fs::symlink_metadata`] classifies a link as neither file nor
/// directory, so hashing it as one would contribute nothing: a
/// `.cargo/config.toml` committed as a symlink would be left out of the
/// fingerprint entirely, and editing the file it points at would leave the
/// stamp matching — the configuration-only invalidation
/// [`cargo_config_inputs`](super::cargo_config_inputs) exists to force. The
/// link's own name is recorded as well, because removing or renaming it changes
/// what Cargo discovers even when the target is untouched.
///
/// The link is resolved from the capability that listed it by the shared
/// [`link_target`](super::super::link_target) resolver — a relative target
/// from that handle, a Windows root-relative target from the volume root that
/// handle reports, and an absolute target through the authority boundary on
/// Windows and the handle walk on Unix — and its target is then walked as the
/// directory or file Cargo would read.
/// Walking it calls back into [`hash_directory`], which cuts a descent that
/// re-enters a directory already on the stack: a link can point at an ancestor,
/// and following that without a bound would never terminate. A dangling link is
/// therefore a read error rather than a silent absence, matching how the rest
/// of this module treats an entry that exists but cannot be read.
///
/// The baseline followed the complete path with `std::fs::metadata`, so the
/// links in the ancestor path, the entry's own link and the links in its target
/// shared one lookup budget. The count carried in [`Entry::traversals`] keeps
/// that accounting: the entry link is added here and the target's links
/// continue from it.
///
/// # Errors
///
/// As [`hash_directory`] and [`link_target::resolve_counting`], and the
/// operating system's loop error when the combined chain exceeds the lookup
/// bound.
fn hash_symlink<H: Hasher>(entry: &Entry<'_>, walk: &mut Walk<'_, H>) -> io::Result<()> {
    entry.name.to_string_lossy().hash(walk.hasher);
    // A named symlink root contributes its name and its target, exactly as it
    // did before the capability conversion. Recording the link's own path as
    // provenance would change the digest for the same tree — a regression the
    // plan forbids — so the relocation safeguard stays limited to ordinary
    // named files, whose base behaviour included it.
    // Read the link through the capability that listed it, so the target is
    // the one that directory contained rather than whatever the logical path
    // names after a replacement. The shared resolver binds relative and
    // root-relative targets to that handle's tree; only an absolute target has
    // a position of its own and goes through the authority boundary.
    let link = entry.parent.read_link_contents(&entry.name)?;
    let mut traversals = entry.traversals.saturating_add(1);
    if traversals > authority::MAX_SYMLINK_TRAVERSALS {
        return Err(authority::loop_error());
    }
    match link_target::resolve_counting(entry.parent, &link, &mut traversals)? {
        Target::Directory(directory) => hash_directory(&directory, entry.path, walk, traversals),
        Target::Entry { parent, name, .. } => {
            // Not a directory, so the target is a file, a socket or a pipe;
            // only the file contributes its contents. `metadata` matches the
            // baseline's `stat`: an entry swapped for a link that leaves this
            // capability is a refused read rather than a silent skip.
            if parent.metadata(&name)?.is_file() {
                let contents = parent.read(&name)?;
                contents.hash(walk.hasher);
            }
            Ok(())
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
fn hash_directory<H: Hasher>(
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
        name.hash(walk.hasher);
        // Each entry is opened through its own containing directory, because
        // the sequence a test supplies need not lie under one root.
        let (parent, entry_name, traversals) = open_entry(&path)?;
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
