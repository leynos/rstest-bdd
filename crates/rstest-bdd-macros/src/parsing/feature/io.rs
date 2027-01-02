//! Reading a feature file and wording its loader diagnostics.
//!
//! The loader parses the original source, so a read failure, a parse failure
//! and a `DocString` location failure reach users as compiler errors raised
//! here rather than by `gherkin`'s own path-based entry points. Each
//! diagnostic names the requested path, and the parse diagnostic prefers the
//! more specific Examples validation when that feature is enabled.

use std::path::Path;

use camino::Utf8PathBuf;
use rstest_bdd_patterns::source::{
    AdmissionError,
    FEATURE_SOURCE_LIMITS,
    SourceLimits,
    read_feature_source as read_bounded_source,
};

use crate::utils::errors::error_to_tokens;
#[cfg(feature = "compile-time-validation")]
use crate::validation::examples::{FeatureText, validate_examples_in_feature_text};

/// Read a feature file through a capability scoped to its directory.
///
/// The path comes from `CARGO_MANIFEST_DIR` joined with the attribute's
/// relative path, so it is absolute in practice; opening the parent directory
/// still avoids granting the read ambient filesystem access. Callers pass the
/// canonical path when one exists, so a symlink is resolved before its parent
/// capability is chosen and a target outside that directory is still
/// readable; diagnostics continue to name the requested path.
pub(super) fn read_feature_source(feature_path: &Path) -> Result<String, AdmissionError> {
    read_bounded_feature_source(feature_path, FEATURE_SOURCE_LIMITS)
}

/// Read a feature file with an explicit admission policy for tests.
#[cfg(test)]
pub(super) fn read_feature_source_with_limits(
    feature_path: &Path,
    limits: SourceLimits,
) -> Result<String, AdmissionError> {
    read_bounded_feature_source(feature_path, limits)
}

/// Read a feature file with an explicit admission policy.
fn read_bounded_feature_source(
    feature_path: &Path,
    limits: SourceLimits,
) -> Result<String, AdmissionError> {
    let parent = feature_path.parent().ok_or_else(|| {
        AdmissionError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "feature path must have a parent directory",
        ))
    })?;
    let file_name = feature_path.file_name().ok_or_else(|| {
        AdmissionError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "feature path must name a file",
        ))
    })?;
    let directory = Utf8PathBuf::from_path_buf(parent.to_path_buf()).map_err(|path| {
        AdmissionError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("feature directory is not valid UTF-8: {}", path.display()),
        ))
    })?;
    let file_name = file_name.to_str().ok_or_else(|| {
        AdmissionError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "feature file name is not valid UTF-8",
        ))
    })?;
    let mut file =
        cap_std::fs_utf8::Dir::open_ambient_dir(directory, cap_std::ambient_authority())?
            .open(file_name)
            .map_err(AdmissionError::Io)?;
    read_bounded_source(&mut file, limits)
}

/// Build the diagnostic for a feature file that cannot be read.
pub(super) fn read_diagnostic(
    feature_path: &Path,
    error: &AdmissionError,
) -> proc_macro2::TokenStream {
    let msg = format!(
        "failed to parse feature file {}: {error}",
        feature_path.display()
    );
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), msg))
}

/// Build the diagnostic for a source whose `DocString`s could not be lowered
/// from the parsed snapshot.
///
/// This reports a bounded-location failure or an AST/source disagreement,
/// naming the feature path so the failure is actionable. The pinned parser
/// rejected the original source before lowering ran, so an ordinary invalid
/// feature still reaches the parse diagnostic instead.
pub(super) fn docstring_diagnostic(
    feature_path: &Path,
    error: &super::docstring::LowerError,
) -> proc_macro2::TokenStream {
    let msg = format!(
        "failed to normalize DocString annotations in feature file {}: {error}",
        feature_path.display()
    );
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), msg))
}

/// Build the diagnostic for a feature source that does not parse.
///
/// Surfaces the Examples validation over the original source first, because
/// that diagnostic is more specific than the parser's.
pub(super) fn parse_diagnostic(
    feature_path: &Path,
    source: &str,
    error: &gherkin::ParseError,
) -> proc_macro2::TokenStream {
    #[cfg(feature = "compile-time-validation")]
    {
        if let Err(validation_err) = validate_examples_in_feature_text(FeatureText::new(source)) {
            return validation_err;
        }
    }
    #[cfg(not(feature = "compile-time-validation"))]
    let _ = source;
    let msg = format!(
        "failed to parse feature file {}: {error}",
        feature_path.display()
    );
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), msg))
}

#[cfg(test)]
mod tests {
    //! Bounded-reader boundary tests for the macro feature loader.

    use std::{io::ErrorKind, path::PathBuf};

    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};
    use rstest_bdd_patterns::source::{ByteDomain, MAX_FEATURE_RAW_BYTES};

    use super::*;

    /// Write `content` as `name` in `directory` through a directory capability.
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
    fn production_cap_admits_exact_fit_and_rejects_one_byte_over() {
        let dir = tempfile::tempdir().expect("temp dir");
        let exact_source = vec![b'a'; MAX_FEATURE_RAW_BYTES];
        let exact = write_fixture(dir.path(), "exact.feature", &exact_source)
            .expect("write exact-fit feature");
        let source = read_feature_source(&exact).expect("the production cap is inclusive");
        assert_eq!(
            source.len(),
            MAX_FEATURE_RAW_BYTES,
            "the exact-fit source must be returned at its full length"
        );

        let oversized_source = vec![b'a'; MAX_FEATURE_RAW_BYTES + 1];
        let oversized = write_fixture(dir.path(), "oversized.feature", &oversized_source)
            .expect("write oversized feature");
        let error =
            read_feature_source(&oversized).expect_err("one byte over the cap must be rejected");
        assert!(
            matches!(
                error,
                AdmissionError::TooLarge {
                    len,
                    limit,
                    domain: ByteDomain::Raw,
                } if len == MAX_FEATURE_RAW_BYTES + 1 && limit == MAX_FEATURE_RAW_BYTES
            ),
            "the production raw cap must reject the first byte over the limit: {error:?}"
        );
    }

    #[test]
    fn bounded_reader_admits_exact_fit_and_rejects_excess() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = write_fixture(dir.path(), "demo.feature", b"abcdef").expect("write feature");
        let limits = SourceLimits::new(6, None);
        let source =
            read_feature_source_with_limits(&path, limits).expect("exact fit must be admitted");
        assert_eq!(source, "abcdef", "the full authored text must be returned");

        let error = read_feature_source_with_limits(&path, SourceLimits::new(5, None))
            .expect_err("one byte over the cap must be rejected");
        assert!(
            matches!(
                error,
                AdmissionError::TooLarge {
                    len: 6,
                    limit: 5,
                    domain: rstest_bdd_patterns::source::ByteDomain::Raw
                }
            ),
            "raw excess must report the observed length and raw limit: {error:?}"
        );
    }

    #[test]
    fn invalid_utf8_and_missing_files_are_distinct() {
        let dir = tempfile::tempdir().expect("temp dir");
        let malformed = write_fixture(dir.path(), "malformed.feature", b"Feature: x\n\xff")
            .expect("write malformed feature");
        let error = read_feature_source(&malformed).expect_err("invalid UTF-8 must fail");
        assert!(
            matches!(error, AdmissionError::InvalidUtf8 { valid_up_to: 11 }),
            "malformed UTF-8 must report its first invalid byte: {error:?}"
        );

        let missing = dir.path().join("missing.feature");
        let error = read_feature_source(&missing).expect_err("missing file must fail");
        match error {
            AdmissionError::Io(io_error) => {
                assert_eq!(
                    io_error.kind(),
                    ErrorKind::NotFound,
                    "missing kind preserved"
                );
            }
            other => panic!("missing file must be an I/O error, got {other:?}"),
        }
    }
}
