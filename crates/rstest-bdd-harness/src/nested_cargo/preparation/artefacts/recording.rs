//! Recording the artefact names a preparation left behind.
//!
//! The exact half of [`artefacts`](super). A stamp records the outputs the
//! preparation produced, beside the dep-info records Cargo uses to decide a
//! unit is current, so the gate can later require every one of them to still
//! exist. Nothing here inspects the tree to judge it: this module only says what
//! was there, and [`artefacts`](super) decides what its absence means.
//!
//! Two kinds of name, both required. A compiled output whose file was removed
//! is one Cargo recompiles, and a unit whose fingerprint record was removed is
//! also one Cargo recompiles even though every output it produced is still
//! present — the record is what says those outputs are current. Neither is
//! recoverable from the other, which is why both are recorded.

use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;

use super::{
    super::{
        Preparation,
        authority,
        layout::{self, Layout},
    },
    ownership,
};

/// The name a recorded output is filed under.
///
/// The unit directory is named relative to the profile and joined with `/` on
/// every platform, so the same tree produces the same stamp text on Windows and
/// on Unix, and a stamp written by one host is readable by another. The
/// directory has to be part of the name: two units in different directories can
/// share a stem, and a record that named only the stem would let one unit's
/// output witness the other's.
pub(super) fn recorded_name(profile: &Path, directory: &Path, output: &str) -> String {
    let relative: Vec<String> = directory.strip_prefix(profile).map_or_else(
        |_| vec![directory.to_string_lossy().into_owned()],
        |relative| {
            relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect()
        },
    );
    if relative.is_empty() {
        return output.to_owned();
    }
    format!("{}/{output}", relative.join("/"))
}

/// The recorded names a layout vouches for, sorted.
///
/// Two kinds of name, both required, for reasons that are independent. A
/// compiled output whose file was removed is one Cargo recompiles. A unit whose
/// fingerprint record was removed is *also* one Cargo recompiles, even though
/// every output it produced is still there, because the record is what says
/// those outputs are current. Recording only outputs therefore admits a tree
/// the next build silently rewrites — and the store itself still looks
/// populated, because emptying one record's directory leaves the others.
///
/// The records come from the store directories the discovery walk found, and
/// each is filed under the unit it belongs to, so the name is qualified by the
/// store and by the unit's own directory exactly as an output is qualified by
/// its unit directory.
///
/// Only names belonging to `owned` are kept, so a family that shares a profile
/// does not vouch for a sibling's units; see the `ownership` module. An empty
/// `owned` keeps every name.
///
/// `owned` must name every package the preparation actually built, dependencies
/// included: declaring only the fixture filters its workspace dependencies out
/// of both lists, so an evicted dependency compares equal to itself and passes.
/// The admission is silent — it names no package — so the caller, the only
/// place the dependency list is known, has to declare it.
///
/// # Errors
///
/// Returns the read error when a unit directory or record directory cannot be
/// listed.
pub(super) fn recorded_names(
    root: &Dir,
    profile: &Path,
    layout: &Layout,
    owned: &[String],
) -> io::Result<Vec<String>> {
    let mut names = unit_names(root, profile, &layout.units)?;
    names.append(&mut record_names(root, profile, &layout.fingerprints)?);
    // A family speaks only for what it built. See the `ownership` module for
    // why the distinction cannot be recovered from the tree itself.
    names.retain(|name| ownership::name_is_owned(name, owned));
    names.sort();
    names.dedup();
    Ok(names)
}

/// The compiled outputs each unit directory holds, qualified by that directory.
///
/// # Errors
///
/// Returns the read error when a unit directory cannot be listed.
pub(super) fn unit_names(root: &Dir, profile: &Path, units: &[PathBuf]) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for directory in units {
        let opened = layout::open_below(root, profile, directory)?;
        for output in layout::outputs_in_within(&opened)? {
            names.push(recorded_name(profile, directory, &output));
        }
    }
    Ok(names)
}

/// The fingerprint records in each store, qualified by store and unit.
///
/// A record is filed under the unit it belongs to, so the name carries both
/// components' worth of path; see [`recorded_names`] for why the record is
/// required at all. Both of Cargo's shapes are read: a profile-level store
/// holding a directory per unit, and a per-unit store holding the records
/// themselves.
///
/// # Errors
///
/// Returns the read error when a store or a record directory cannot be listed.
pub(super) fn record_names(
    root: &Dir,
    profile: &Path,
    stores: &[PathBuf],
) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for store in stores {
        names.extend(store_records(root, profile, store)?);
    }
    Ok(names)
}

/// The records one store holds, in whichever of Cargo's two shapes it has.
///
/// A per-unit store holds its unit's records directly; a profile-level one
/// holds a directory per unit. Each store is one or the other, so one of the
/// two halves below contributes nothing.
///
/// # Errors
///
/// Returns the read error when the store or a record directory cannot be
/// listed.
fn store_records(root: &Dir, profile: &Path, store: &Path) -> io::Result<Vec<String>> {
    let opened = layout::open_below(root, profile, store)?;
    let mut names: Vec<String> = layout::loose_records_within(&opened, store)?
        .iter()
        .map(|file| recorded_name(profile, store, file))
        .collect();
    for unit in layout::record_directories_within(&opened)? {
        let unit_path = store.join(&unit);
        let entries = unit_entries(&opened, &unit)?;
        names.extend(
            entries
                .iter()
                .map(|file| recorded_name(profile, &unit_path, file)),
        );
    }
    Ok(names)
}

/// The records one unit directory of `store` holds, by name.
///
/// The directory is opened through the store capability. The store may list a
/// symbolic link whose directory lies outside itself, which the capability
/// refuses to follow: the shared resolver opens a relative target from the
/// store handle that listed the link and an absolute target at the authority
/// boundary, so the records are read as the baseline read them without
/// reopening a replaceable logical path.
///
/// # Errors
///
/// Returns the listing error for a unit directory the capability cannot open
/// and cannot classify as outward, and the resolver's error for an outward
/// target it cannot reach.
fn unit_entries(opened: &Dir, unit: &OsStr) -> io::Result<Vec<String>> {
    match opened.open_dir(unit) {
        Ok(directory) => layout::names_in(&directory),
        Err(error) if layout::is_outward(&error) => outward_record_directory(opened, unit)?
            .map_or_else(|| Ok(Vec::new()), |directory| layout::names_in(&directory)),
        Err(error) => Err(error),
    }
}

/// The directory an outward-linked record entry names, when it is one.
///
/// `None` means the link's target is not a directory, which contributes no
/// records. The target text is read through the store capability that listed
/// it, and the shared resolver binds a relative target to that handle and
/// routes an absolute one through the authority.
///
/// # Errors
///
/// Returns the link read error, the shared resolver's error when the target
/// cannot be reached, and the authority's error when an absolute target cannot
/// be opened.
fn outward_record_directory(opened: &Dir, unit: &OsStr) -> io::Result<Option<Dir>> {
    layout::resolve_link(opened, unit)
}

/// Record the artefact names a freshly prepared family vouches for.
///
/// Called after the preparation command succeeded, so the names are what that
/// command actually left rather than what it was expected to leave. One list
/// per [`Preparation::artefacts`] entry, in that order.
///
/// A profile that does not exist records nothing rather than failing: the
/// caller runs [`super::verify_structural`] first, which has already refused that
/// state with the diagnosis worth reporting. Reaching here with one absent
/// would mean an eviction between the two calls, and an empty record there is
/// still refused by [`super::verify_recorded`]'s structural half.
///
/// A name that is not valid Unicode is recorded lossily: every real unit name is
/// ASCII, and refusing on one would fail a preparation for a reason it cannot
/// name.
///
/// # Errors
///
/// Returns the read error when a profile that exists cannot be inspected.
pub(in crate::nested_cargo::preparation) fn record(
    preparation: &Preparation,
) -> io::Result<Vec<Vec<String>>> {
    let claimed = ownership::claimed(preparation);
    preparation
        .artefacts
        .iter()
        .map(|profile| record_profile(profile, &claimed))
        .collect()
}

/// Record one profile through the capability discovery used.
///
/// The profile is opened once: discovery descends through that handle, and the
/// listings that compute the recorded names reopen each discovered directory
/// relative to the same handle. A profile replaced between the two stages is
/// therefore either fully old or fully new, never a mixture.
///
/// A profile that does not exist records nothing rather than failing; see
/// [`record`] for why.
///
/// # Errors
///
/// Returns the read error when the profile exists but cannot be inspected.
fn record_profile(profile: &Path, claimed: &[String]) -> io::Result<Vec<String>> {
    let root = match authority::open_dir(profile) {
        Ok(root) => root,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let layout = layout::discover_within(&root, profile)?;
    recorded_names(&root, profile, &layout, claimed)
}
