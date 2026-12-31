//! Reading a feature file and wording its loader diagnostics.
//!
//! The loader parses a rewritten source, so a read failure and a parse failure
//! reach users as compiler errors raised here rather than by `gherkin`'s own
//! path-based entry points. Both diagnostics name the requested path. A parse
//! diagnostic prefers a substantiated Examples width mismatch over the
//! parser's own error only when `compile-time-validation` is enabled; without
//! it the parser error is reported unchanged.

use std::path::Path;

use camino::Utf8PathBuf;

use crate::utils::errors::error_to_tokens;
#[cfg(feature = "compile-time-validation")]
use crate::validation::examples::validate_examples_in_feature_text;

/// Read a feature file through a capability scoped to its directory.
///
/// The path comes from `CARGO_MANIFEST_DIR` joined with the attribute's
/// relative path, so it is absolute in practice; opening the parent directory
/// still avoids granting the read ambient filesystem access. Callers pass the
/// canonical path when one exists, so a symlink is resolved before its parent
/// capability is chosen and a target outside that directory is still
/// readable; diagnostics continue to name the requested path.
pub(super) fn read_feature_source(feature_path: &Path) -> std::io::Result<String> {
    let parent = feature_path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "feature path must have a parent directory",
        )
    })?;
    let file_name = feature_path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "feature path must name a file",
        )
    })?;
    let directory = Utf8PathBuf::from_path_buf(parent.to_path_buf()).map_err(|path| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("feature directory is not valid UTF-8: {}", path.display()),
        )
    })?;
    let file_name = file_name.to_str().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "feature file name is not valid UTF-8",
        )
    })?;
    cap_std::fs_utf8::Dir::open_ambient_dir(directory, cap_std::ambient_authority())?
        .read_to_string(file_name)
}

/// Build the diagnostic for a feature file that cannot be read.
pub(super) fn read_diagnostic(
    feature_path: &Path,
    error: &std::io::Error,
) -> proc_macro2::TokenStream {
    let msg = format!(
        "failed to parse feature file {}: {error}",
        feature_path.display()
    );
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), msg))
}

/// Build the diagnostic for a feature source that does not parse.
///
/// With `compile-time-validation` enabled, a substantiated Examples width
/// mismatch is more specific than the parser's error and replaces it. Without
/// the feature, the parser error is reported unchanged.
pub(super) fn parse_diagnostic(
    feature_path: &Path,
    source: &str,
    error: &gherkin::ParseError,
) -> proc_macro2::TokenStream {
    #[cfg(feature = "compile-time-validation")]
    if let Err(validation_err) = validate_examples_in_feature_text(source) {
        return validation_err;
    }
    #[cfg(not(feature = "compile-time-validation"))]
    let _ = source;
    let msg = format!(
        "failed to parse feature file {}: {error}",
        feature_path.display()
    );
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), msg))
}
