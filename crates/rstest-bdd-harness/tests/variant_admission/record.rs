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
const FORMAT_VERSION: u32 = 1;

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

/// Why a reader could not use a record; each message names the remedy.
#[derive(Debug)]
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
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(RecordMiss::Missing),
        Err(error) => return Err(RecordMiss::Malformed(error.to_string())),
    };
    let stored: Stored =
        serde_json::from_slice(&bytes).map_err(|error| RecordMiss::Malformed(error.to_string()))?;
    if stored.format != FORMAT_VERSION || stored.key != key {
        return Err(RecordMiss::Stale);
    }
    Ok(stored.observed)
}

#[cfg(test)]
mod tests {
    //! Record acceptance and key composition, checked without a compile.

    use super::*;

    #[test]
    fn a_current_record_is_read_under_a_matching_key() {
        let dir = tempfile::tempdir().expect("a record directory");
        let path = dir.path().join(RECORD_FILE);
        let observed = sample();
        publish(&path, "key".to_owned(), observed.clone()).expect("publish");
        let loaded = load(&path, "key").expect("current record");
        assert_eq!(loaded, observed, "the current record must round-trip");
    }

    #[test]
    fn another_key_or_format_is_stale_and_absence_is_missing() {
        let dir = tempfile::tempdir().expect("a record directory");
        let path = dir.path().join(RECORD_FILE);
        assert!(
            matches!(load(&path, "key"), Err(RecordMiss::Missing)),
            "an absent record must report as missing"
        );
        publish(&path, "old".to_owned(), sample()).expect("publish");
        assert!(
            matches!(load(&path, "key"), Err(RecordMiss::Stale)),
            "a record for another key must report as stale"
        );
        let text = fs::read_to_string(&path).expect("read");
        let mut value: serde_json::Value = serde_json::from_str(&text).expect("json");
        let Some(object) = value.as_object_mut() else {
            panic!("the published record must be a JSON object");
        };
        object.insert("format".to_owned(), serde_json::json!(0));
        fs::write(&path, serde_json::to_vec(&value).expect("json")).expect("write");
        assert!(
            matches!(load(&path, "old"), Err(RecordMiss::Stale)),
            "a record for another format must report as stale even with its own key"
        );
    }

    #[test]
    fn corrupt_or_truncated_records_are_malformed_and_name_the_remedy() {
        let dir = tempfile::tempdir().expect("a record directory");
        let path = dir.path().join(RECORD_FILE);
        fs::write(&path, b"{\"format\":1,").expect("write");
        let error = load(&path, "key").expect_err("a truncated record must be malformed");
        let text = error.describe();
        assert!(
            text.contains(PREPARATION_COMMAND),
            "the refusal must name the focused preparation command: {text}"
        );
    }

    #[test]
    fn discard_removes_only_an_existing_record() {
        let dir = tempfile::tempdir().expect("a record directory");
        let path = dir.path().join(RECORD_FILE);
        discard(&path).expect("absent record is fine");
        publish(&path, "key".to_owned(), sample()).expect("publish");
        discard(&path).expect("existing record is removed");
        assert!(!path.exists(), "the discard must remove the record");
    }

    #[test]
    fn the_key_changes_with_every_part() {
        let base = compose_key(
            "inputs",
            "rustc",
            &[("RUSTFLAGS".to_owned(), "-D".to_owned())],
        );
        let changed_inputs = compose_key(
            "other",
            "rustc",
            &[("RUSTFLAGS".to_owned(), "-D".to_owned())],
        );
        let changed_toolchain = compose_key(
            "inputs",
            "other",
            &[("RUSTFLAGS".to_owned(), "-D".to_owned())],
        );
        let changed_settings = compose_key(
            "inputs",
            "rustc",
            &[("RUSTFLAGS".to_owned(), "-W".to_owned())],
        );
        assert_ne!(base, changed_inputs, "inputs must change the key");
        assert_ne!(base, changed_toolchain, "the toolchain must change the key");
        assert_ne!(base, changed_settings, "the settings must change the key");
    }

    fn sample() -> Observed {
        Observed {
            variants: ExperimentA::sample(),
            rebuild: ExperimentB::sample(),
        }
    }
}
