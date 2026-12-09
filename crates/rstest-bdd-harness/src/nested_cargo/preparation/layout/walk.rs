//! The discovery walk below one profile capability.
//!
//! Split from [`layout`](super) so the only code that descends into
//! directories reads on its own and the parent module keeps its naming rules
//! within the repository's file budget. The walk is capability-shaped: the
//! profile is opened once by the caller, and every directory below it is
//! entered through `Dir::open_dir` on an entry of the directory above, so no
//! step re-names an ambient path.
//!
//! Descending uses the entry's own file type, which does not follow a symbolic
//! link — the same rule `std::fs::DirEntry::file_type` gave the previous
//! implementation. A link is therefore classified by what it is, not by what it
//! points at, and the walk never leaves the tree it was opened on.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use cap_std::fs::{Dir, DirEntry};

use super::{INCREMENTAL, Layout, MAX_DEPTH, dep_info_stem, is_fingerprint_store};

/// One directory's entry names and the subdirectories to descend into.
struct Listing {
    /// Every entry name, sorted.
    names: Vec<String>,
    /// The directories the walk may enter, with the name each was listed under
    /// and the logical path it was reached by. The name is kept rather than an
    /// open handle so a directory's width cannot exhaust the process's
    /// descriptors: each child is opened when it is visited and dropped
    /// afterwards.
    subdirectories: Vec<(OsString, PathBuf)>,
}

/// Discover the unit and fingerprint directories below an open `profile`.
///
/// `profile` is the logical path the capability was opened on. It is what the
/// layout records, so a caller sees the same absolute paths the walk visited.
/// Absence of the profile itself has already been decided by the caller; every
/// listing fault below here is a read fault.
///
/// # Errors
///
/// Returns the read error when any visited directory cannot be listed, or an
/// entry's type cannot be read. A directory that cannot be inspected must
/// refuse the preparation rather than be read as an empty one, which is the
/// unsafe direction.
pub(in crate::nested_cargo::preparation) fn discover_within(
    root: &Dir,
    profile: &Path,
) -> io::Result<Layout> {
    let mut layout = Layout::default();
    visit(root, profile, 0, &mut layout)?;
    // Sorted so the record built from these paths — and therefore the stamp
    // written from it — is stable across runs. `read_dir` order is the
    // filesystem's, and an unsorted list would rewrite the stamp every time.
    layout.units.sort();
    layout.fingerprints.sort();
    Ok(layout)
}

/// Record `directory` and walk the subdirectories below it, depth first.
///
/// The recursion holds one open handle per level rather than one per listed
/// entry, so a profile whose `build/` tree is thousands of directories wide
/// cannot exhaust the process's descriptors. The depth bound keeps the stack
/// and the handles it holds bounded as well.
///
/// # Errors
///
/// As [`discover_within`].
fn visit(directory: &Dir, path: &Path, depth: usize, layout: &mut Layout) -> io::Result<()> {
    // `depth == 0` is the profile itself, so its children are the level Cargo's
    // incremental cache lives at.
    let listing = listing_of(directory, depth == 0, path)?;
    classify(path, &listing, layout);
    if depth >= MAX_DEPTH {
        return Ok(());
    }
    for (name, child_path) in listing.subdirectories {
        // Opened for exactly this subtree and dropped before the next sibling,
        // so the live handle count is the depth, not the width.
        let child = directory.open_dir(&name)?;
        visit(&child, &child_path, depth + 1, layout)?;
    }
    Ok(())
}

/// Record what `directory` contributes to `layout`.
///
/// Two independent questions, neither of which can shorten the other: whether
/// the directory holds units, and whether it is a populated fingerprint store.
fn classify(directory: &Path, listing: &Listing, layout: &mut Layout) {
    if listing
        .names
        .iter()
        .any(|name| dep_info_stem(name).is_some())
    {
        layout.units.push(directory.to_path_buf());
    }
    if is_fingerprint_store(directory) && !listing.names.is_empty() {
        layout.fingerprints.push(directory.to_path_buf());
    }
}

/// Whether `entry` is a directory the walk should descend into.
///
/// Its own predicate so the loop body stays one branch: the Whitaker suite's
/// `conditional_max_n_branches` refuses an `if` that nests three tests, and
/// naming the rule makes it checkable.
///
/// `prune_incremental` is only true for the profile's own children, so the
/// cache is excluded at the one level Cargo keeps it and nowhere else.
///
/// # Errors
///
/// Returns the read error when the entry's file type cannot be read.
fn is_walkable(entry: &DirEntry, prune_incremental: bool) -> io::Result<bool> {
    if !entry.file_type()?.is_dir() {
        return Ok(false);
    }
    Ok(!(prune_incremental && entry.file_name() == INCREMENTAL))
}

/// Read one directory's entry names and its immediate subdirectories.
///
/// Every iteration step is propagated with `?`. The listing is lazy, so a fault
/// partway through arrives from the loop rather than from the call, and it must
/// refuse the preparation rather than be counted as an entry — the same
/// fail-open direction the caller's error arm guards.
///
/// Subdirectories are identified by the entry's own file type, without a second
/// `stat`, and entered through that entry's capability. A profile can hold
/// thousands of entries and this runs once per preparation.
///
/// # Errors
///
/// Returns the read error when the directory cannot be listed, an entry's type
/// or name cannot be read, or a directory entry cannot be opened.
fn listing_of(directory: &Dir, prune_incremental: bool, logical: &Path) -> io::Result<Listing> {
    let mut names = Vec::new();
    let mut subdirectories = Vec::new();
    for entry in directory.entries()? {
        let entry = entry?;
        if is_walkable(&entry, prune_incremental)? {
            let name = entry.file_name();
            subdirectories.push((name.clone(), logical.join(&name)));
        }
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(Listing {
        names,
        subdirectories,
    })
}
