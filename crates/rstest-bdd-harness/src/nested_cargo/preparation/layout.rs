//! Where Cargo actually put the units, and how to find them again.
//!
//! Cargo's build-directory layout is explicitly not a stable interface, and the
//! release that changed it said so: 1.100.0 moved every compiled unit from
//! `<profile>/deps` to `<profile>/build/<pkg>/<hash>/out`, keeping the same
//! files under a different shape, with no stable opt-out. Naming a directory is
//! therefore not something this module can do. It discovers them instead.
//!
//! What it relies on is rustc's contract rather than Cargo's placement: rustc
//! writes a unit's dep-info record into the `--out-dir` that holds that unit's
//! outputs. A directory containing `.d` records is therefore a directory holding
//! units, whatever Cargo called it and wherever Cargo put it, and the outputs
//! that unit produced are the same-stem entries beside its record. That holds in
//! both layouts this workspace builds under, which is what makes the check
//! survive the change that broke its predecessor.
//!
//! Two structural facts are still required of a prepared profile, because each
//! is what makes Cargo skip a rebuild: it must hold at least one such unit
//! directory, and it must hold at least one non-empty fingerprint store — the
//! directory Cargo reads to decide those units are still current.

mod walk;

use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;
pub(super) use walk::discover_within;

use super::authority;

/// Cargo's incremental-compilation cache.
///
/// It holds scratch state Cargo regenerates rather than reusable units, and on
/// a real workspace it is the largest directory under a profile by an order of
/// magnitude. Pruned so the walk costs one listing per real unit directory
/// instead of tens of thousands of entries.
const INCREMENTAL: &str = "incremental";

/// The names a fingerprint store directory is given.
///
/// A profile-level store is `.fingerprint`; the per-unit store inside
/// `build/<pkg>/<hash>` is `fingerprint`. Both hold the records Cargo reads to
/// decide a unit is current, so either satisfies the structural check.
const FINGERPRINT_STORE_DIRS: [&str; 2] = [PER_UNIT_STORE, ".fingerprint"];

/// The name of the store Cargo 1.100.0 gives each unit inside its own
/// `build/<pkg>/<hash>` directory.
const PER_UNIT_STORE: &str = "fingerprint";

/// How far below the profile the discovery walk descends.
///
/// Measured against both layouts: `<profile>/deps` is one level down,
/// `<profile>/build/<pkg>-<hash>` two, and `<profile>/build/<pkg>/<hash>/out`
/// four. The bound is deliberately generous rather than exact, so a layout that
/// gains a level is still discovered; it exists only to keep the walk away from
/// a symlinked cycle, which would otherwise not terminate.
const MAX_DEPTH: usize = 6;

/// The directories a profile actually holds its work in.
#[derive(Debug, Default)]
pub(super) struct Layout {
    /// Directories holding at least one rustc dep-info record.
    pub(super) units: Vec<PathBuf>,
    /// Non-empty directories holding Cargo's fingerprint records.
    pub(super) fingerprints: Vec<PathBuf>,
}

impl Layout {
    /// Whether this layout still holds what a preparation needs.
    ///
    /// Both halves are required. A profile with units but no fingerprint store
    /// is one Cargo rebuilds, because it holds no record saying those units are
    /// current; a profile with a store but no units is one with nothing for a
    /// record to speak about. Either state costs the timed assertion the cold
    /// build this check exists to keep out of it.
    pub(super) fn is_usable(&self) -> bool {
        !self.units.is_empty() && !self.fingerprints.is_empty()
    }
}

/// Discover the unit and fingerprint directories below `profile`.
///
/// A profile that does not exist is reported as an absent layout — no units, no
/// store — rather than as an error: that is the ordinary eviction this check
/// exists to name, and a bare `No such file or directory` would replace a
/// precise diagnosis with a filesystem message.
///
/// # Errors
///
/// Returns the read error for any failure other than absence. An unreadable
/// directory must refuse the preparation rather than be read as an empty one,
/// which is the unsafe direction: it would let a tree that cannot be inspected
/// pass as a prepared tree.
#[cfg(test)]
pub(super) fn discover(profile: &Path) -> io::Result<Layout> {
    // The capability is opened here, once, and everything below it is named
    // relative to the handle. Absence is tolerated only at the profile itself:
    // a missing subdirectory mid-walk is a read fault, because a tree that
    // changed under the walk cannot be vouched for.
    match authority::open_dir(profile) {
        Ok(root) => discover_within(&root, profile),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Layout::default()),
        Err(error) => Err(error),
    }
}

/// Whether `directory` is named as one of Cargo's fingerprint stores.
fn is_fingerprint_store(directory: &Path) -> bool {
    directory
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| FINGERPRINT_STORE_DIRS.contains(&name))
}

/// The entry names in `directory`, sorted.
///
/// Sorting keeps the recorded list — which becomes part of the stamp — stable
/// across runs, for the reason [`discover`] gives.
///
/// # Errors
///
/// Returns the read error when the directory cannot be listed or an entry
/// cannot be named.
#[cfg(test)]
pub(super) fn entries_of(directory: &Path) -> io::Result<Vec<String>> {
    names_in(&authority::open_dir(directory)?)
}

/// Open `path`, which must lie below `profile`, through `root`.
///
/// Recording uses this to name every discovered directory relative to the
/// profile handle the discovery walk used, instead of reopening the ambient
/// path. A path outside the profile is a programming fault rather than a
/// filesystem state, and is reported as such.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] when `path` is not below `profile`,
/// and otherwise as [`Dir::open_dir`].
pub(super) fn open_below(root: &Dir, profile: &Path, path: &Path) -> io::Result<Dir> {
    let relative = path.strip_prefix(profile).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is not below the profile {}",
                path.display(),
                profile.display()
            ),
        )
    })?;
    // A `.d` file directly in the profile makes the profile itself a recorded
    // unit directory, so the relative path is empty; the root handle is that
    // directory.
    if relative.as_os_str().is_empty() {
        return root.try_clone();
    }
    root.open_dir(relative)
}

/// The entry names in an open directory, sorted.
///
/// # Errors
///
/// Returns the read error when the directory cannot be listed or an entry
/// cannot be named.
pub(super) fn names_in(directory: &Dir) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = directory
        .entries()?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<_>>()?;
    names.sort();
    Ok(names)
}

/// The records an open per-unit `store` holds directly, sorted.
///
/// `store_path` is the logical path the handle was opened on; it is read only
/// for the store's own name, which decides whether Cargo writes loose records
/// here at all.
///
/// # Errors
///
/// Returns the read error when the store cannot be listed or an entry's type
/// cannot be read.
pub(super) fn loose_records_within(store: &Dir, store_path: &Path) -> io::Result<Vec<String>> {
    if store_path.file_name() != Some(OsStr::new(PER_UNIT_STORE)) {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in store.entries()? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// The per-unit record directories an open `store` holds, by name, sorted.
///
/// `store_path` names the same directory for the symlink probe and for
/// diagnostics; all listing and descent return to the handle. The names are
/// kept rather than paths so [`recording`](super::artefacts) can open each
/// through the same capability instead of reopening an ambient path.
///
/// # Errors
///
/// Returns the read error when the store cannot be listed or an entry's type
/// cannot be read.
pub(super) fn record_directories_within(
    store: &Dir,
    store_path: &Path,
) -> io::Result<Vec<OsString>> {
    let mut directories = Vec::new();
    for entry in store.entries()? {
        let entry = entry?;
        let name = entry.file_name();
        // `Path::is_dir` follows a symbolic link, so a record directory
        // reached through one has always been walked as a directory. The
        // link's target is asked of the listing capability first, which keeps
        // the answer tied to the tree that was listed; only a target outside
        // it needs the authority boundary, and an entry that cannot be
        // examined is skipped exactly as `is_dir` skipped it.
        let is_directory = match entry.file_type() {
            Ok(file_type) if file_type.is_symlink() => {
                is_directory_target(store, &name, store_path)
            }
            Ok(file_type) => file_type.is_dir(),
            Err(_) => false,
        };
        if is_directory {
            directories.push(name);
        }
    }
    directories.sort();
    Ok(directories)
}

/// Whether the entry a symlink `name` points at is a directory.
///
/// The listing capability answers while the target stays inside it. A target
/// outside the store is the documented authority expansion, because the walk
/// accepted it through `Path::is_dir`; a dangling or unreadable link is
/// skipped, as `is_dir` skipped it.
fn is_directory_target(store: &Dir, name: &OsStr, store_path: &Path) -> bool {
    match store.metadata(name) {
        Ok(metadata) => metadata.is_dir(),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            outward_target_is_directory(store, name, store_path)
        }
        Err(_) => false,
    }
}

/// Whether an outward link's target is a directory.
///
/// The link's target text is read through the capability that listed it; only
/// a relative target needs the store's logical path to resolve it.
fn outward_target_is_directory(store: &Dir, name: &OsStr, store_path: &Path) -> bool {
    let Ok(target) = store.read_link_contents(name) else {
        return false;
    };
    let target = if target.is_absolute() {
        target
    } else {
        store_path.join(target)
    };
    authority::metadata(&target).is_ok_and(|metadata| metadata.is_dir())
}

/// Split a dep-info file name into its unit stem.
///
/// Returns `None` for anything that is not a `.d` record, so an unrelated entry
/// in the directory — an `.rlib`, a `.rmeta`, a build script's output — is never
/// mistaken for one.
fn dep_info_stem(name: &str) -> Option<&str> { name.strip_suffix(".d") }

/// The outputs in `present` that belong to the unit with `stem`.
///
/// This is a *rule about rustc's naming*, not a list of extensions, and it is
/// used only to discover which entries belong together — never to decide that a
/// tree is usable. An earlier version used it for the decision itself and was
/// wrong: see the `artefacts` module documentation.
///
/// The rule uses what is stable: rustc names a library output
/// `lib<stem>.<something>` and a linked binary `<stem>` or `<stem>.<something>`
/// (`.exe` on Windows). Anchoring on the stem and requiring a separator keeps
/// the pairing from matching a different unit whose name merely starts with the
/// same characters.
fn is_output_of(name: &str, stem: &str) -> bool {
    // A record's own name must not count as its output: `unit.d` matches the
    // binary form because `.d` is a dot-extension, so a unit with no output
    // would otherwise appear to witness itself.
    if name == format!("{stem}.d") {
        return false;
    }
    // A library: `lib<stem>` followed by an extension.
    let library = name
        .strip_prefix("lib")
        .and_then(|rest| rest.strip_prefix(stem))
        .is_some_and(|extension| extension.starts_with('.'));
    // A linked binary: exactly `<stem>`, or `<stem>.<extension>`.
    let binary = name
        .strip_prefix(stem)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    library || binary
}

/// The contiguous run of `sorted` whose entries begin with `prefix`.
///
/// `sorted` is in byte order, so every name carrying a given prefix is
/// contiguous and the run can be found without visiting the rest of the
/// listing. `partition_point` answers in `0..=len`, so the start is always a
/// valid slice index; the end is the first entry that no longer carries the
/// prefix, or the end of the listing.
fn prefixed_range<'a, 'name>(sorted: &'a [&'name str], prefix: &str) -> &'a [&'name str] {
    let first = sorted.partition_point(|name| *name < prefix);
    let rest = sorted.get(first..).unwrap_or_default();
    let length = rest
        .iter()
        .take_while(|name| name.starts_with(prefix))
        .count();
    rest.get(..length).unwrap_or_default()
}

/// Add the entries of `sorted` that are outputs of the unit with `stem`.
///
/// Every output of `stem` begins with either `stem` or `lib<stem>`, which
/// `is_output_of` then confirms. Those two ranges are disjoint from each other
/// and each visits only entries that could match, so the work stays
/// proportional to the outputs rather than to the listing.
fn collect_outputs_of(stem: &str, sorted: &[&str], outputs: &mut BTreeSet<String>) {
    for prefix in [stem.to_owned(), format!("lib{stem}")] {
        let candidates = prefixed_range(sorted, &prefix);
        outputs.extend(
            candidates
                .iter()
                .filter(|name| is_output_of(name, stem))
                .map(|name| (*name).to_owned()),
        );
    }
}

/// The outputs a directory's dep-info records describe.
///
/// These are the units Cargo will recompile if their outputs go missing, so they
/// are exactly the names a preparation must be able to vouch for.
///
/// The directory is listed once and the pairing is driven from the records
/// rather than by rescanning: one entry can only ever be an output of the one
/// stem it is named for, so everything a record can match shares that record's
/// prefix. A real unit directory holds thousands of entries and this runs once
/// per preparation, so the walk is over prefixes of the sorted listing instead
/// of over the whole listing once per record.
///
/// # Errors
///
/// Returns the read error when the directory cannot be listed.
#[cfg(test)]
pub(super) fn outputs_in(directory: &Path) -> io::Result<Vec<String>> {
    outputs_in_within(&authority::open_dir(directory)?)
}

/// The outputs an open unit directory's dep-info records describe.
///
/// # Errors
///
/// Returns the read error when the directory cannot be listed or an entry
/// cannot be named.
pub(super) fn outputs_in_within(directory: &Dir) -> io::Result<Vec<String>> {
    let present = names_in(directory)?;
    // Every lookup below is a slice of the sorted listing.
    let sorted: Vec<&str> = present.iter().map(String::as_str).collect();

    let mut outputs: BTreeSet<String> = BTreeSet::new();
    for stem in sorted.iter().filter_map(|name| dep_info_stem(name)) {
        collect_outputs_of(stem, &sorted, &mut outputs);
    }
    Ok(outputs.into_iter().collect())
}

#[cfg(test)]
mod tests;
