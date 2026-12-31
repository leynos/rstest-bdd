//! Hashing one entry of the input walk.
//!
//! Split from the parent walk module so the directory-open race handling and
//! the symbolic-link hashing stay together and the parent file stays within
//! the line budget. A directory component is opened without following links,
//! so a link that replaces the classified directory in the open window is
//! discovered and followed through the walk's own traversal count.

use std::{
    hash::{Hash as _, Hasher},
    io,
};

use cap_std::fs::Dir;

use super::{
    super::markers::{
        KIND_DIRECTORY,
        KIND_FILE,
        KIND_OTHER,
        KIND_SYMLINK,
        PROVENANCE_KIND,
        is_cache_directory,
    },
    Entry,
    Walk,
    hash_directory,
};
use crate::nested_cargo::preparation::{
    authority,
    link_target::{self, Target},
};

/// Feed one file or directory tree into the digest.
pub(super) fn hash_entry<H: Hasher>(
    entry: &Entry<'_>,
    walk: &mut Walk<'_, H>,
) -> std::io::Result<()> {
    let metadata = entry.parent.symlink_metadata(&entry.name)?;
    // The kind is recorded before anything the entry contributes, so the same
    // name cannot mean two different things in two trees.
    if metadata.file_type().is_symlink() {
        return hash_as_link(entry, walk);
    }
    if metadata.is_file() {
        let Some(contents) = read_classified_file(entry, walk)? else {
            return hash_as_link(entry, walk);
        };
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
        contents.hash(walk.hasher);
        return Ok(());
    }
    if !metadata.is_dir() {
        // A socket or a pipe: nothing a fixture build reads, but its arrival
        // beside an input is still a change to the tree.
        KIND_OTHER.hash(walk.hasher);
        return Ok(());
    }
    // The directory is opened without following links: a link that replaces
    // the classified directory before the open is then discovered here and
    // followed through [`hash_symlink`], which charges its link to the walk's
    // traversal count instead of entering the replacement unchecked.
    if let Some(directory) = open_directory(entry, walk)? {
        if is_cache_directory(&directory)? {
            // A directory Cargo tagged as a cache tree is build output and is
            // skipped before its kind reaches the hash.
            return Ok(());
        }
        KIND_DIRECTORY.hash(walk.hasher);
        hash_directory(&directory, entry.path, walk, entry.traversals)
    } else {
        hash_as_link(entry, walk)
    }
}

/// Hash the entry as the symbolic link it is now known to be.
fn hash_as_link<H: Hasher>(entry: &Entry<'_>, walk: &mut Walk<'_, H>) -> std::io::Result<()> {
    KIND_SYMLINK.hash(walk.hasher);
    hash_symlink(entry, walk)
}

/// Read a classified regular-file entry without following a link.
///
/// The file is opened with the no-follow mode, so a link that replaced the
/// classified file in the read window is refused rather than followed without
/// charging the walk's budget. `Ok(None)` means the entry became a link before
/// the open and the caller must hash it as one; any other failure is the
/// open's own error.
///
/// The test-only hook runs immediately before the open, so a case can replace
/// the component in the classification-to-open window.
fn read_classified_file<H: Hasher>(
    entry: &Entry<'_>,
    walk: &mut Walk<'_, H>,
) -> std::io::Result<Option<Vec<u8>>> {
    #[cfg(test)]
    if let Some(mut before_open) = walk.take_before_entry_open() {
        before_open()?;
    }
    #[cfg(not(test))]
    let _ = walk;
    match authority::open_nofollow(entry.parent, &entry.name) {
        Ok(mut file) => {
            let mut contents = Vec::new();
            io::Read::read_to_end(&mut file, &mut contents)?;
            Ok(Some(contents))
        }
        Err(open_error) => reclassify_refused(entry, open_error),
    }
}

/// Open a classified directory entry without following a link, or report that
/// the entry became a link before the open.
///
/// The test-only hook runs immediately before the open, so a case can replace
/// the component in the classification-to-open window.
fn open_directory<H: Hasher>(
    entry: &Entry<'_>,
    walk: &mut Walk<'_, H>,
) -> std::io::Result<Option<Dir>> {
    #[cfg(test)]
    if let Some(mut before_open) = walk.take_before_entry_open() {
        before_open()?;
    }
    #[cfg(not(test))]
    let _ = walk;
    match authority::open_dir_nofollow(entry.parent, &entry.name) {
        Ok(directory) => Ok(Some(directory)),
        Err(open_error) => reclassify_refused(entry, open_error),
    }
}

/// Report whether a refused no-follow open found a link that replaced the
/// classified entry.
///
/// A link discovered at the open is returned as `Ok(None)` so the caller
/// reclassifies the entry; any other refusal propagates unchanged.
fn reclassify_refused<T>(entry: &Entry<'_>, open_error: io::Error) -> io::Result<Option<T>> {
    let is_link = entry
        .parent
        .symlink_metadata(&entry.name)
        .is_ok_and(|metadata| metadata.file_type().is_symlink());
    if is_link { Ok(None) } else { Err(open_error) }
}

/// Hash a symbolic link as the target Cargo would read through it.
///
/// [`std::fs::symlink_metadata`] classifies a link as neither file nor
/// directory, so hashing it as one would contribute nothing: a
/// `.cargo/config.toml` committed as a symlink would be left out of the
/// fingerprint entirely, and editing the file it points at would leave the
/// stamp matching — the configuration-only invalidation
/// [`cargo_config_inputs`](super::super::cargo_config_inputs) exists to force.
/// The link's own name is recorded as well, because removing or renaming it
/// changes what Cargo discovers even when the target is untouched.
///
/// The link is resolved from the capability that listed it by the shared
/// [`link_target`](crate::nested_cargo::preparation::link_target) resolver — a
/// relative target from that handle, a Windows root-relative target from the
/// volume root that handle reports, and an absolute target through the
/// authority boundary on Windows and the handle walk on Unix — and its target
/// is then walked as the directory or file Cargo would read. Walking it calls
/// back into [`hash_directory`], which cuts a descent that re-enters a
/// directory already on the stack: a link can point at an ancestor, and
/// following that without a bound would never terminate. A dangling link is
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
fn hash_symlink<H: Hasher>(entry: &Entry<'_>, walk: &mut Walk<'_, H>) -> std::io::Result<()> {
    entry.name.to_string_lossy().hash(walk.hasher);
    // A named symlink root contributes its name and its target, exactly as it
    // did before the capability conversion. Recording the link's own path as
    // provenance would change the digest for the same tree — a regression the
    // plan forbids — so the relocation safeguard stays limited to ordinary
    // named files, whose base behaviour included it.
    let resolved = Resolved {
        parent: entry.parent,
        name: &entry.name,
        path: entry.path,
        traversals: entry.traversals,
    };
    hash_link_from(&resolved, walk)
}

/// An entry below an open parent, with the link budget that reached it.
///
/// Grouping the name, its logical path and the traversal count keeps the
/// link-following helpers within the repository's argument limit while making
/// clear that the count belongs to the entry being read.
struct Resolved<'a> {
    /// The capability on the directory holding the entry.
    parent: &'a Dir,
    /// The entry's own name below `parent`.
    name: &'a std::ffi::OsStr,
    /// The logical path the entry was reached by.
    path: &'a std::path::Path,
    /// Links already followed when the entry was resolved.
    traversals: usize,
}

/// Follow the link `resolved.name` below its parent, charging it and its
/// target's links to the shared traversal count.
///
/// The link is read through the capability that listed it, so the target is
/// the one that directory contained rather than whatever the logical path
/// names after a replacement. The shared resolver binds relative and
/// root-relative targets to that handle's tree; only an absolute target has a
/// position of its own and goes through the authority boundary.
fn hash_link_from<H: Hasher>(
    resolved: &Resolved<'_>,
    walk: &mut Walk<'_, H>,
) -> std::io::Result<()> {
    let link = resolved.parent.read_link_contents(resolved.name)?;
    let mut traversals = resolved.traversals.saturating_add(1);
    if traversals > authority::MAX_SYMLINK_TRAVERSALS {
        return Err(authority::loop_error());
    }
    match link_target::resolve_counting(resolved.parent, &link, &mut traversals)? {
        Target::Directory(directory) => {
            if is_cache_directory(&directory)? {
                // A link into a tagged cache tree contributes its name and
                // link kind, but the tagged tree itself is build output.
                return Ok(());
            }
            hash_directory(&directory, resolved.path, walk, traversals)
        }
        Target::Entry { parent, name, .. } => {
            let next = Resolved {
                parent: &parent,
                name: &name,
                path: resolved.path,
                traversals,
            };
            hash_resolved_entry(&next, walk)
        }
    }
}

/// Hash a resolved non-directory entry, keeping the link budget bound to the
/// read.
///
/// The resolver has already followed any link at this name, but a link that
/// replaces the entry before the read would otherwise be followed by the
/// metadata and read calls without being charged to the shared traversal
/// count. The entry is reclassified without following, and a link found here
/// is resolved through the same counted walk. A directory replacement is
/// hashed as the baseline's `stat` would have hashed it; sockets and pipes
/// contribute nothing, as before.
fn hash_resolved_entry<H: Hasher>(
    resolved: &Resolved<'_>,
    walk: &mut Walk<'_, H>,
) -> std::io::Result<()> {
    let metadata = resolved.parent.symlink_metadata(resolved.name)?;
    if metadata.file_type().is_symlink() {
        return hash_link_from(resolved, walk);
    }
    // The hook runs after the classification and before the no-follow open,
    // so a test can replace the classified entry in that window.
    #[cfg(test)]
    if let Some(mut before_open) = walk.take_before_entry_open() {
        before_open()?;
    }
    if metadata.is_dir() {
        return hash_resolved_directory(resolved, walk);
    }
    if metadata.is_file() {
        return hash_resolved_file(resolved, walk);
    }
    Ok(())
}

/// Hash a resolved entry that is currently a directory, or follow it when a
/// link replaced it before the no-follow open.
fn hash_resolved_directory<H: Hasher>(
    resolved: &Resolved<'_>,
    walk: &mut Walk<'_, H>,
) -> std::io::Result<()> {
    match authority::open_dir_nofollow(resolved.parent, resolved.name) {
        Ok(directory) => {
            if is_cache_directory(&directory)? {
                return Ok(());
            }
            hash_directory(&directory, resolved.path, walk, resolved.traversals)
        }
        Err(_) if is_symlink_now(resolved.parent, resolved.name) => hash_link_from(resolved, walk),
        Err(error) => Err(error),
    }
}

/// Hash a resolved entry that is currently a regular file, or follow it when
/// a link replaced it before the no-follow open.
fn hash_resolved_file<H: Hasher>(
    resolved: &Resolved<'_>,
    walk: &mut Walk<'_, H>,
) -> std::io::Result<()> {
    match authority::open_nofollow(resolved.parent, resolved.name) {
        Ok(mut file) => {
            let mut contents = Vec::new();
            io::Read::read_to_end(&mut file, &mut contents)?;
            contents.hash(walk.hasher);
            Ok(())
        }
        Err(_) if is_symlink_now(resolved.parent, resolved.name) => hash_link_from(resolved, walk),
        Err(error) => Err(error),
    }
}

/// Whether `name` below `parent` is now a symbolic link.
fn is_symlink_now(parent: &Dir, name: &std::ffi::OsStr) -> bool {
    parent
        .symlink_metadata(name)
        .is_ok_and(|metadata| metadata.file_type().is_symlink())
}
