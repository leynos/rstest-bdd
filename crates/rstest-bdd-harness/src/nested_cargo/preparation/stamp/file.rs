//! Where a stamp lives and what reading it back means.
//!
//! This module only reads. It names the file a family writes, opens it, and
//! reports what it found — a match, an absence, or a read failure. Deciding
//! what any of those means for a run belongs to the caller, because the two
//! runners reach opposite conclusions from the same answer.

use std::{
    ffi::OsStr,
    io::{self, Read as _},
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;

use super::{
    super::{
        Preparation,
        authority,
        link_target::{self, Target},
    },
    fingerprint::{Fingerprint, fingerprint_with},
    format::{PREPARED_FILE_SUFFIX, Stamp, parse},
};

/// The stamp file protecting `preparation.directory`.
pub(in crate::nested_cargo::preparation) fn stamp_path(preparation: &Preparation) -> PathBuf {
    preparation
        .directory
        .join(format!(".{}{}", preparation.family, PREPARED_FILE_SUFFIX))
}

/// The stamp at `stamp` if it was written for exactly `fingerprint`.
///
/// Returns `Ok(None)` for a missing stamp and for one whose fingerprint
/// differs. Both are "not prepared", which is the safe answer: the caller
/// prepares again or fails fast rather than admitting a timed assertion
/// against a tree the stamp does not describe.
///
/// An unreadable stamp is neither a match nor an absence, and the two runners
/// reach opposite conclusions from it: under `nextest` a non-match fails the
/// test, while under `cargo test` it re-prepares. Deciding that here would
/// force the `nextest` case to report a missing stamp for a tree that is
/// present but unreadable — a diagnosis the reader cannot act on. Returning the
/// error keeps the choice, and the cause, at the boundary that owns the runner
/// policy.
///
/// This query is silent by design. It reports what it found and nothing else,
/// so the boundary that applies the runner policy is also the one place that
/// decides what to log. Logging here as well would write the same failure twice
/// on the `cargo test` path, and would put a side effect on a function whose
/// contract is otherwise just a read.
///
/// # Errors
///
/// Returns the read error when the stamp exists but cannot be read. Treating
/// that as "not prepared" would silently discard a stamp that may well
/// describe a warm tree, and the caller would pay for the rebuild with no
/// indication of why.
pub(in crate::nested_cargo::preparation) fn matching_stamp(
    stamp: &Path,
    fingerprint: &Fingerprint,
) -> io::Result<Option<Stamp>> {
    Ok(match_stamp(read_stamp_file(stamp)?, fingerprint))
}

/// What reading the stamp file found, before its text is compared.
///
/// The distinction is the whole of the stamp's absence policy: both a missing
/// directory and a missing file mean "no stamp", while every other read fault
/// must reach the caller. Keeping the two apart here is what lets
/// [`matching_stamp`] return `None` for an absence and an error for a loop.
enum StampFile {
    /// No stamp file is there, because neither it nor its directory exists.
    Absent,
    /// The stamp file was read.
    Read(String),
}

/// Read `stamp` through a capability on the directory that holds it.
///
/// # Errors
///
/// Returns the read error when the stamp exists but cannot be read, and when
/// its directory exists but cannot be opened. Absence — of the directory or of
/// the file — is reported as [`StampFile::Absent`], not as an error.
fn read_stamp_file(stamp: &Path) -> io::Result<StampFile> {
    let (directory, name) = match authority::open_parent(stamp) {
        Ok(pair) => pair,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(StampFile::Absent),
        Err(error) => return Err(error),
    };
    read_stamp_within(&directory, &name)
}

/// Match a stamp read from an already-open directory.
///
/// Closing over the directory handle lets the regression (rename and replace
/// the logical directory after opening) exercise the read without a race.
#[cfg(all(test, unix))]
pub(in crate::nested_cargo::preparation) fn matching_stamp_within(
    directory: &Dir,
    name: &OsStr,
    fingerprint: &Fingerprint,
) -> io::Result<Option<Stamp>> {
    matching_stamp_within_after_resolve(directory, name, fingerprint, || {})
}

/// Match a stamp while running `after_resolve` between resolution and read.
///
/// Tests use the closure to replace the resolved target before the read, so a
/// target that was checked as a directory cannot instead be read as a file.
#[cfg(test)]
pub(in crate::nested_cargo::preparation) fn matching_stamp_within_after_resolve(
    directory: &Dir,
    name: &OsStr,
    fingerprint: &Fingerprint,
    after_resolve: impl FnOnce(),
) -> io::Result<Option<Stamp>> {
    Ok(match_stamp(
        read_stamp_within_with(directory, name, after_resolve)?,
        fingerprint,
    ))
}

/// Compare a read stamp file with `fingerprint`, treating absence as no match.
fn match_stamp(file: StampFile, fingerprint: &Fingerprint) -> Option<Stamp> {
    match file {
        StampFile::Absent => None,
        StampFile::Read(text) => parse(&text, fingerprint),
    }
}

/// Read `name` below `directory` as a stamp.
///
/// The capability refuses a link whose target leaves `directory`.
/// `fs::read_to_string` followed such a link, so admission keeps the answer a
/// stamp reached that way produced. The link is read through `directory` and
/// resolved from the same handle by the shared link-target resolver, so a
/// renamed and replaced directory cannot substitute another tree's stamp.
/// A genuine permission fault fails again there rather than becoming a missing
/// stamp.
///
/// # Errors
///
/// Returns the read error when the entry exists but cannot be read. Absence of
/// the file is reported as [`StampFile::Absent`].
fn read_stamp_within(directory: &Dir, name: &OsStr) -> io::Result<StampFile> {
    read_stamp_within_with(directory, name, || {})
}

/// Read `name` below `directory`, running `after_resolve` before the target
/// is read once an outward link has been resolved.
fn read_stamp_within_with(
    directory: &Dir,
    name: &OsStr,
    after_resolve: impl FnOnce(),
) -> io::Result<StampFile> {
    match directory.read_to_string(name) {
        Ok(text) => Ok(StampFile::Read(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(StampFile::Absent),
        Err(error) if is_outward_refusal(&error) => {
            read_outward_stamp(directory, name, error, after_resolve)
        }
        Err(error) => Err(error),
    }
}

/// Whether a capability refused to follow a link out of its directory.
fn is_outward_refusal(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
    )
}

/// Read a stamp whose link target leaves `directory`.
///
/// The target text comes from `directory` itself. Resolving it from that
/// handle keeps the answer bound to the listed tree; if the entry is not a
/// link, the original refusal is returned unchanged. `after_resolve` runs
/// after the link target is resolved and before the resolved entry is read.
fn read_outward_stamp(
    directory: &Dir,
    name: &OsStr,
    refusal: io::Error,
    after_resolve: impl FnOnce(),
) -> io::Result<StampFile> {
    let target = match directory.read_link_contents(name) {
        Ok(target) => target,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(StampFile::Absent),
        Err(_) => return Err(refusal),
    };
    match read_link_target(directory, &target, after_resolve) {
        Ok(found) => Ok(found),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(StampFile::Absent),
        Err(error) => Err(error),
    }
}

/// Read the file or directory a link target below `directory` names, running
/// `after_resolve` between resolution and the read of the resolved entry.
///
/// The link is resolved with [`link_target::resolve_named`]. A target ending
/// in `.` comes back as the opened directory handle, so the read of `.`
/// enforces the directory requirement through that handle and a replacement
/// file cannot be read as the target. A directory named with a trailing
/// separator, or a non-directory, is opened below its parent as
/// `std::fs::read_to_string` opened it: a readable directory fails the open
/// with `EISDIR` (including one whose mode denies search), and an unreadable
/// one with `EACCES`. A named entry the spelling required to be a directory
/// is opened with a trailing separator, so a regular file that replaced it is
/// refused with `ENOTDIR`. The link holding `target` counts as the first
/// traversal of its chain, preserving the baseline's loop refusal at the
/// limit.
fn read_link_target(
    directory: &Dir,
    target: &Path,
    after_resolve: impl FnOnce(),
) -> io::Result<StampFile> {
    let resolved = link_target::resolve_named(directory, target)?;
    after_resolve();
    let mut file = match resolved {
        Target::Directory(directory) => return directory.read_to_string(".").map(StampFile::Read),
        Target::Entry {
            parent,
            name,
            requires_directory,
        } => {
            if requires_directory {
                let mut spelled = name.clone();
                spelled.push("/");
                parent.open(spelled)?
            } else {
                parent.open(&name)?
            }
        }
    };
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(StampFile::Read(text))
}

/// What reading the stamp found, before any runner policy is applied.
///
/// This is the raw answer [`matching_stamp`] gives, named as a value so the
/// admission query and the gate can share one comparison instead of each
/// spelling out "build the fingerprint, read the stamp, tell a match from an
/// absence from a read failure". It does not decide anything: what a missing
/// stamp means, and what an unreadable one means, are the runners' business
/// and stay at the boundary that owns the policy.
#[derive(Debug)]
pub(in crate::nested_cargo::preparation) enum StampDecision {
    /// The stamp was written for exactly this fingerprint.
    Matching(Stamp),
    /// No stamp file is there.
    Missing,
    /// A stamp is there but its fingerprint differs, so it describes an
    /// earlier build of other inputs.
    Stale,
    /// The stamp exists but cannot be read.
    Unreadable(io::Error),
}

/// A fingerprint and the stamp answer read against it.
///
/// They travel together because the fingerprint is what makes a stamp matching
/// or stale, and a caller that later writes a stamp needs the same fingerprint
/// it judged against. Returning only the decision would force that caller to
/// recompose it, and two compositions of one value are two chances to differ.
#[derive(Debug)]
pub(in crate::nested_cargo::preparation) struct StampReading {
    /// What a stamp must record for the tree to count as prepared.
    pub(in crate::nested_cargo::preparation) fingerprint: Fingerprint,
    /// What the stamp at `stamp_path` recorded.
    pub(in crate::nested_cargo::preparation) decision: StampDecision,
}

/// Resolve the toolchain and read the stamp against the fingerprint it yields.
///
/// The one place the gate and the admission query agree on what "the stamp
/// says" means, so
/// [`admit`](super::super::lifecycle::admit) admitting a tree and
/// the gate returning at the stamp cannot diverge. Reading a stamp is the whole
/// job: the artefact inspection that follows a match is the caller's, because
/// only the caller knows whether an eviction is a refusal or a reason to
/// rebuild.
///
/// A read failure is an answer here rather than an error, because it is a fact
/// about the tree the caller asked about. What it means for the run — fail fast
/// under Nextest, prepare over under `cargo test` — stays at the boundary that
/// owns the runner policy.
///
/// # Errors
///
/// Returns the probe's error, so a toolchain that cannot be identified stops
/// the caller before any stamp is read.
pub(in crate::nested_cargo::preparation) fn read_stamp<P>(
    preparation: &Preparation,
    probe: P,
) -> io::Result<StampReading>
where
    P: FnOnce() -> io::Result<String>,
{
    let fingerprint = fingerprint_with(preparation, probe)?;
    let stamp = stamp_path(preparation);
    let decision = match read_stamp_file(&stamp) {
        Ok(StampFile::Absent) => StampDecision::Missing,
        // A file that was read but does not describe this fingerprint is a
        // stale stamp; a missing one never reaches this arm.
        Ok(StampFile::Read(text)) => {
            parse(&text, &fingerprint).map_or(StampDecision::Stale, StampDecision::Matching)
        }
        Err(error) => StampDecision::Unreadable(error),
    };
    Ok(StampReading {
        fingerprint,
        decision,
    })
}
