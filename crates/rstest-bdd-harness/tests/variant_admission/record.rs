//! The versioned record the variant-admission preparation publishes.
//!
//! One record carries both experiments' observations so a reader can never see
//! a current-looking observation from one experiment beside a missing one from
//! the other. It is keyed by the inputs that determine what the experiments
//! compile: the harness and repository source, the Cargo configuration Cargo
//! would read, the effective nested build settings, and the resolved toolchain.
//! Temporary paths and runner-only variables never enter the key, so a later
//! process under a different target root or runner can still reuse a record a
//! preparation wrote.
//!
//! Publication is atomic: the old record is removed before preparation starts,
//! the new one is written to a temporary sibling and renamed into place only
//! after both experiments have finished, and a failure leaves neither a partial
//! record nor a stale current one.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash as _, Hasher as _},
    io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use super::experiment::{ExperimentA, ExperimentB};

/// The record's own format version; an older or newer shape is a miss.
///
/// Version 2 changed the survivor predicate from `exists()` to `is_file()`, so
/// a record written by the weaker check is not a current record.
const FORMAT_VERSION: u32 = 2;

/// The file name the record is published under inside the scratch root.
pub(super) const RECORD_FILE: &str = ".variant-admission-record.json";

/// The remediation every refusal names so a reader knows what to run.
pub(super) const PREPARATION_COMMAND: &str =
    "make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness --test variant_admission'";

/// Distinguishes temporary sibling files written by concurrent processes.
static TEMPORARY_WRITES: AtomicU64 = AtomicU64::new(0);

/// Both experiments' observations, as readers consume them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Observed {
    /// The shared-profile experiment.
    pub(super) variants: ExperimentA,
    /// The clean-and-rebuild control.
    pub(super) rebuild: ExperimentB,
}

/// The on-disk record: the format, the admission key, and the observations.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    format: u32,
    key: String,
    observed: Observed,
}

/// What one preparation did, for the caller's log line.
#[derive(Debug)]
pub(super) struct Prepared {
    /// Whether a current record was restored instead of running the experiments.
    pub(super) reused: bool,
    /// The record now published at the record path.
    pub(super) observed: Observed,
}

/// The parsed record at `path`, or `None` when it is absent or unreadable.
///
/// A record that cannot be parsed is treated like an absent one: preparation
/// discards whatever is there and rebuilds. The unreadable file's removal error
/// is reported by [`discard`], so a permission failure is never mistaken for
/// absence.
fn peek(path: &Path) -> Option<Stored> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Reuse a current record, or run `run` and publish its observation.
///
/// The previous record is removed before `key` is called, so a failed or
/// interrupted key probe leaves no current record. A previous record that was
/// already current is written back after the probe: removing it only marks the
/// preparation's start, and nothing compiled between the two reads.
///
/// # Errors
///
/// Returns the error from removing the previous record, computing the key,
/// running the experiments, or publishing the replacement.
pub(super) fn prepare(
    path: &Path,
    key: impl FnOnce() -> io::Result<String>,
    run: impl FnOnce() -> io::Result<Observed>,
) -> io::Result<Prepared> {
    let previous = peek(path);
    discard(path)?;
    let key = key()?;
    if let Some(stored) = previous.filter(|stored| is_current(stored, &key)) {
        publish(path, key, stored.observed.clone())?;
        return Ok(Prepared {
            reused: true,
            observed: stored.observed,
        });
    }
    let observed = run()?;
    publish(path, key, observed.clone())?;
    Ok(Prepared {
        reused: false,
        observed,
    })
}

/// Whether a parsed record has the current shape and the expected key.
fn is_current(stored: &Stored, key: &str) -> bool {
    stored.format == FORMAT_VERSION && stored.key == key
}

/// Why a reader could not use a record; each message names the remedy.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum RecordMiss {
    /// No record has been published at the expected path.
    Missing,
    /// The record was written for different inputs or settings.
    Stale,
    /// A record file exists but cannot be read as the current format.
    Malformed(String),
}

impl RecordMiss {
    /// Turn the miss into the message an assertion case reports.
    pub(super) fn describe(&self) -> String {
        match self {
            Self::Missing => {
                format!("no variant-admission record; run `{PREPARATION_COMMAND}` before this case")
            }
            Self::Stale => format!(
                "the variant-admission record was written for other inputs or settings; run \
                 `{PREPARATION_COMMAND}` again"
            ),
            Self::Malformed(error) => format!(
                "the variant-admission record is malformed ({error}); run `{PREPARATION_COMMAND}` \
                 to replace it"
            ),
        }
    }
}

/// Compose the admission key from the input hash, toolchain and settings.
///
/// `inputs` is the hash of the repository files and Cargo configuration;
/// `settings` are the sorted build-relevant environment variables. Each part
/// is length-prefixed by [`Hash`] itself, so no value or separator inside one
/// part can forge another.
pub(super) fn compose_key(inputs: &str, toolchain: &str, settings: &[(String, String)]) -> String {
    let mut hasher = DefaultHasher::new();
    FORMAT_VERSION.hash(&mut hasher);
    inputs.hash(&mut hasher);
    toolchain.hash(&mut hasher);
    settings.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Remove any previous record so an interrupted preparation leaves none.
///
/// # Errors
///
/// Returns any error other than the record being absent.
pub(super) fn discard(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Publish `observed` under `key` by renaming a fully written sibling.
///
/// # Errors
///
/// Returns the serialization error, and any error creating the directory,
/// writing the temporary sibling or renaming it into place; a failed write
/// removes the sibling rather than leaving it behind.
pub(super) fn publish(path: &Path, key: String, observed: Observed) -> io::Result<()> {
    let stored = Stored {
        format: FORMAT_VERSION,
        key,
        observed,
    };
    let json = serde_json::to_vec(&stored).map_err(io::Error::other)?;
    let Some(parent) = path.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("record path {} has no parent directory", path.display()),
        ));
    };
    fs::create_dir_all(parent)?;
    let name = path.file_name().map_or_else(
        || String::from("record"),
        |n| n.to_string_lossy().into_owned(),
    );
    let serial = TEMPORARY_WRITES.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(".{name}.{}.{serial}.tmp", std::process::id()));
    if let Err(error) = fs::write(&temporary, &json) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

/// Read the record at `path` when it is current for `key`.
///
/// # Errors
///
/// Returns [`RecordMiss`] describing why the record cannot be used; never
/// spawns a process and never writes to the filesystem.
pub(super) fn load(path: &Path, key: &str) -> Result<Observed, RecordMiss> {
    let stored = read_stored(path)?;
    if !is_current(&stored, key) {
        return Err(RecordMiss::Stale);
    }
    Ok(stored.observed)
}

/// Parse the record at `path`, reporting absence or corruption directly.
///
/// # Errors
///
/// As [`load`], except that a well-formed record is returned without a key
/// check.
fn read_stored(path: &Path) -> Result<Stored, RecordMiss> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(RecordMiss::Missing),
        Err(error) => return Err(RecordMiss::Malformed(error.to_string())),
    };
    serde_json::from_slice(&bytes).map_err(|error| RecordMiss::Malformed(error.to_string()))
}

/// The record an assertion case reads, or the message telling it what to do.
///
/// The record's presence and shape are checked before `key` is computed, so a
/// reader on an unprepared tree reports the focused remedy without spending a
/// toolchain probe; a failing probe still names the remedy alongside its own
/// error, because the record cannot be judged without it.
///
/// # Errors
///
/// Returns the reader-facing message for a missing, malformed, stale or
/// unprobeable record; every message names [`PREPARATION_COMMAND`].
pub(super) fn reader_outcome(
    path: &Path,
    key: impl FnOnce() -> io::Result<String>,
) -> Result<Observed, String> {
    if let Err(miss) = read_stored(path) {
        return Err(miss.describe());
    }
    let key = match key() {
        Ok(key) => key,
        Err(error) => {
            return Err(format!(
                "the record key could not be computed: {error}; run `{PREPARATION_COMMAND}` to \
                 rebuild the record"
            ));
        }
    };
    load(path, &key).map_err(|miss| miss.describe())
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
