//! Public Rust-indexing entry points and internal scenario-binding results.
//!
//! [`index_rust_file`] and [`index_rust_source`] expose step-definition
//! indexing for paths and borrowed text, while the crate-internal
//! `_with_bindings` and `index_rust_source_for_save` variants also return
//! scenario-binding metadata for the language server. Every entry point
//! applies the Rust-source admission policy from `rstest_bdd_patterns::source`
//! before parsing: disk files flow through `read_source_with` under
//! `RUST_SOURCE_LIMITS` with `LineFeedPolicy::RawOnly`, and borrowed text is
//! checked with `check_rust_memory`, so raw length and UTF-8 failures map to
//! distinct typed payloads inside `RustStepIndexError::Read(InvalidData)`
//! while other read errors keep their own `ErrorKind`. Admitted text is handed
//! to the parent module `indexing/rust/mod.rs`, which parses it once with
//! `syn` and collects step definitions, diagnostics, and parameter metadata
//! from that syntax tree.

use std::path::{Path, PathBuf};

use rstest_bdd_patterns::source::{
    AdmissionError,
    LineFeedPolicy,
    RUST_SOURCE_LIMITS,
    check_rust_memory,
    read_source_with,
};

use super::{
    super::{IndexedScenarioBinding, RustStepIndexError, RustStepIndexResult},
    scenario_bindings::ScenarioBindingIndexDiagnostic,
};

/// Typed failure carried in `Read(InvalidData)` for Rust admission rejections.
#[derive(Debug, thiserror::Error)]
enum RustSourceAdmissionError {
    /// Raw source length exceeded the Rust cap.
    #[error("rust source is too large: {len} bytes exceeds the raw limit {limit}")]
    TooLarge {
        /// Observed raw length for in-memory text, or the first rejected
        /// length (the raw cap plus one) when a disk stream exceeded the cap
        /// during reading.
        len: usize,
        /// Inclusive raw byte cap.
        limit: usize,
    },
    /// Disk source bytes were not valid UTF-8.
    #[error("rust source is not valid UTF-8 at byte {valid_up_to}")]
    InvalidUtf8 {
        /// Offset of the first invalid byte sequence.
        valid_up_to: usize,
    },
}

/// Rust step and scenario-binding indexes produced by one source traversal.
#[derive(Debug)]
pub(crate) struct RustSourceIndexResult {
    /// Existing public step-index result.
    pub(crate) steps: RustStepIndexResult,
    /// Internal scenario bindings used by language-server lookups.
    pub(crate) scenario_bindings: Vec<IndexedScenarioBinding>,
    /// Recoverable diagnostics emitted while indexing scenario bindings.
    pub(crate) scenario_binding_diagnostics: Vec<ScenarioBindingIndexDiagnostic>,
}

/// Convert a shared admission rejection to the Rust index error surface.
fn rust_admission_error(error: AdmissionError) -> RustStepIndexError {
    match error {
        AdmissionError::TooLarge { len, limit, .. } => {
            RustStepIndexError::Read(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                RustSourceAdmissionError::TooLarge { len, limit },
            ))
        }
        AdmissionError::InvalidUtf8 { valid_up_to } => {
            RustStepIndexError::Read(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                RustSourceAdmissionError::InvalidUtf8 { valid_up_to },
            ))
        }
        AdmissionError::Io(error) => RustStepIndexError::Read(error),
    }
}

/// Parse and index a Rust source file from disk.
///
/// # Errors
///
/// Returns [`RustStepIndexError::Read`] when the file cannot be opened or read,
/// when its raw size exceeds the 2 MiB inclusive cap, or when its bytes are not
/// valid UTF-8. Raw-cap and UTF-8 rejections are carried as typed
/// `RustSourceAdmissionError` payloads with
/// [`std::io::ErrorKind::InvalidData`], while open and other I/O failures keep
/// their own [`std::io::ErrorKind`]. Returns [`RustStepIndexError::Parse`] when
/// the admitted source cannot be parsed by `syn`.
///
/// # Examples
///
/// ```
/// use rstest_bdd_server::indexing::index_rust_file;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let path = std::env::temp_dir().join(format!(
///     "rstest-bdd-server-index-rust-file-{}-{}.rs",
///     std::process::id(),
///     std::time::SystemTime::now()
///         .duration_since(std::time::UNIX_EPOCH)?
///         .as_nanos(),
/// ));
/// std::fs::write(&path, "#[given(\"a message\")]\nfn a_message() {}\n")?;
///
/// let index = index_rust_file(&path)?;
/// assert_eq!(index.index.path, path);
///
/// # std::fs::remove_file(&index.index.path).ok();
/// # Ok(())
/// # }
/// ```
pub fn index_rust_file(path: &Path) -> Result<RustStepIndexResult, RustStepIndexError> {
    index_rust_file_with_bindings(path).map(|result| result.steps)
}

/// Parse a Rust file together with its internal scenario-binding metadata.
pub(crate) fn index_rust_file_with_bindings(
    path: &Path,
) -> Result<RustSourceIndexResult, RustStepIndexError> {
    index_rust_file_with_limits(path, RUST_SOURCE_LIMITS)
}

/// Read and index a Rust file with an explicit admission policy.
fn index_rust_file_with_limits(
    path: &Path,
    limits: rstest_bdd_patterns::source::SourceLimits,
) -> Result<RustSourceIndexResult, RustStepIndexError> {
    // Keep the ambient path authority the public `index_rust_file` contract
    // implies; the bounded reader replaces unbounded read_to_string without
    // creating a second copy, and the capability open preserves the OS error
    // kind for missing or unreadable files.
    let mut file = cap_std::fs::File::open_ambient(path, cap_std::ambient_authority())?;
    let source = read_source_with(&mut file, limits, LineFeedPolicy::RawOnly)
        .map_err(rust_admission_error)?;
    super::parse_rust_source_with_bindings(path.to_path_buf(), &source)
}

/// Parse and index Rust step definitions from source text.
///
/// This is intended for language-server integrations that receive saved text
/// from the client and want to avoid a race with filesystem writes.
///
/// # Errors
///
/// Returns [`RustStepIndexError::Read`] when the borrowed text exceeds the
/// 2 MiB inclusive raw cap, carried as a typed `RustSourceAdmissionError`
/// payload with [`std::io::ErrorKind::InvalidData`]. Returns
/// [`RustStepIndexError::Parse`] when the admitted source cannot be parsed by
/// `syn`.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
///
/// use rstest_bdd_server::indexing::index_rust_source;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let source = "#[when]\nfn do_the_thing() {}\n";
/// let index = index_rust_source(PathBuf::from("steps.rs"), source)?;
/// assert_eq!(index.index.step_definitions.len(), 1);
///
/// let step = index.index.step_definitions.first().expect("indexed step");
/// assert_eq!(step.pattern, "do the thing");
/// # Ok(())
/// # }
/// ```
pub fn index_rust_source(
    path: PathBuf,
    source: &str,
) -> Result<RustStepIndexResult, RustStepIndexError> {
    index_rust_source_with_bindings(path, source).map(|result| result.steps)
}

/// Parse Rust source together with its internal scenario-binding metadata.
pub(crate) fn index_rust_source_with_bindings(
    path: PathBuf,
    source: &str,
) -> Result<RustSourceIndexResult, RustStepIndexError> {
    index_rust_source_with_limits(path, source, RUST_SOURCE_LIMITS)
}

/// Parse borrowed Rust source with an explicit admission policy.
fn index_rust_source_with_limits(
    path: PathBuf,
    source: &str,
    limits: rstest_bdd_patterns::source::SourceLimits,
) -> Result<RustSourceIndexResult, RustStepIndexError> {
    check_rust_memory(source, limits).map_err(rust_admission_error)?;
    super::parse_rust_source_with_bindings(path, source)
}

/// Parse Rust source supplied by a save notification.
///
/// The parser borrows the source only, so the handler passes the same
/// borrowed slice rather than an owned `String` that would force a clone of
/// the save payload.
pub(crate) fn index_rust_source_for_save(
    path: PathBuf,
    source: &str,
) -> Result<RustSourceIndexResult, RustStepIndexError> {
    index_rust_source_with_bindings(path, source)
}

#[cfg(test)]
mod tests {
    //! Admission-boundary tests for borrowed, owned, and disk Rust indexing.

    use std::io::ErrorKind;

    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};
    use rstest_bdd_patterns::source::SourceLimits;

    use super::*;

    /// Write a fixture file through an ambient capability scoped to `directory`.
    fn write_fixture(directory: &Path, name: &str, content: &[u8]) -> std::io::Result<PathBuf> {
        let root = Utf8Path::from_path(directory).ok_or_else(|| {
            std::io::Error::new(
                ErrorKind::InvalidData,
                "temporary directory path must be UTF-8",
            )
        })?;
        let capability = Dir::open_ambient_dir(root, ambient_authority())?;
        capability.write(name, content)?;
        Ok(directory.join(name))
    }

    #[test]
    fn borrowed_rust_source_admits_exact_fit_and_rejects_one_byte_over() {
        let source = "fn step() {}";
        let limits = SourceLimits::new(source.len(), None);
        let fits = index_rust_source_with_limits(PathBuf::from("fits.rs"), source, limits);
        let fit_error = fits.err().map(|error| error.to_string());
        assert!(
            fit_error.is_none(),
            "a source at the inclusive raw cap must index: {fit_error:?}"
        );
        let over =
            index_rust_source_with_limits(PathBuf::from("over.rs"), &format!("{source} "), limits);
        let Err(RustStepIndexError::Read(error)) = over else {
            panic!("a source one byte over the cap must fail as an I/O error");
        };
        assert_eq!(
            error.kind(),
            ErrorKind::InvalidData,
            "raw excess is reported as InvalidData"
        );
        let payload = error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<RustSourceAdmissionError>())
            .expect("too-large payload must be typed");
        assert!(
            matches!(payload, RustSourceAdmissionError::TooLarge { len, limit } if *len == source.len() + 1 && *limit == source.len()),
            "the typed payload must report the observed length and limit: {payload:?}"
        );
    }

    #[test]
    fn disk_rust_source_uses_raw_cap_and_is_distinct_from_invalid_utf8() {
        let dir = tempfile::tempdir().expect("temp dir");
        let oversized = write_fixture(dir.path(), "oversized.rs", b"fn step() {}\n")
            .expect("write oversized fixture");
        let error = index_rust_file_with_limits(&oversized, SourceLimits::new(4, None))
            .expect_err("oversized disk source must fail");
        let RustStepIndexError::Read(io_error) = error else {
            panic!("disk admission failures are I/O errors");
        };
        assert_eq!(
            io_error.kind(),
            ErrorKind::InvalidData,
            "oversized disk source is reported as InvalidData"
        );
        assert!(
            matches!(
                io_error
                    .get_ref()
                    .and_then(|inner| inner.downcast_ref::<RustSourceAdmissionError>()),
                Some(RustSourceAdmissionError::TooLarge { len: 5, limit: 4 })
            ),
            "disk excess reports the first rejected raw length: {io_error:?}"
        );

        let malformed = write_fixture(dir.path(), "malformed.rs", b"fn step() {}\n\xff")
            .expect("write malformed fixture");
        let error = index_rust_file_with_limits(&malformed, RUST_SOURCE_LIMITS)
            .expect_err("malformed UTF-8 must fail");
        let RustStepIndexError::Read(io_error) = error else {
            panic!("malformed UTF-8 maps to an I/O error");
        };
        assert_eq!(
            io_error.kind(),
            ErrorKind::InvalidData,
            "malformed UTF-8 is reported as InvalidData"
        );
        assert!(
            matches!(
                io_error
                    .get_ref()
                    .and_then(|inner| inner.downcast_ref::<RustSourceAdmissionError>()),
                Some(RustSourceAdmissionError::InvalidUtf8 { valid_up_to: 13 })
            ),
            "malformed UTF-8 carries its own typed payload: {io_error:?}"
        );

        let missing = dir.path().join("missing.rs");
        let error = index_rust_file_with_limits(&missing, RUST_SOURCE_LIMITS)
            .expect_err("missing file must fail");
        let RustStepIndexError::Read(io_error) = error else {
            panic!("missing file maps to Read");
        };
        assert_eq!(
            io_error.kind(),
            ErrorKind::NotFound,
            "an open failure must preserve its ErrorKind"
        );
    }
}
