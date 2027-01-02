//! Loading a feature file into the shared cache entry.
//!
//! Resolving a requested path, checking that it names a readable file, running
//! the bounded read, and parsing once (reparsing only when a DocString
//! annotation rewrite requires derived text) all live here. Raw Examples table
//! spans are validated before the entry is cached because the pinned parser
//! truncates overlong rows.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rstest_bdd_patterns::source::ensure_feature_terminal_lf;

use super::{
    cache::{
        FeatureEntry,
        cache_keys,
        lookup_cached_feature,
        parse_feature_source as parse_source_seam,
        register_feature_aliases,
    },
    docstring,
    io::{docstring_diagnostic, parse_diagnostic, read_diagnostic, read_feature_source},
};
use crate::utils::errors::error_to_tokens;

/// Validate that the feature path exists and points to a file.
fn validate_feature_file_exists(feature_path: &Path) -> Result<(), syn::Error> {
    match std::fs::metadata(feature_path) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => {
            let msg = format!("feature path is not a file: {}", feature_path.display());
            Err(syn::Error::new(proc_macro2::Span::call_site(), msg))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let msg = format!("feature file not found: {}", feature_path.display());
            Err(syn::Error::new(proc_macro2::Span::call_site(), msg))
        }
        Err(e) => {
            let msg = format!(
                "failed to access feature file ({}): {}",
                feature_path.display(),
                e
            );
            Err(syn::Error::new(proc_macro2::Span::call_site(), msg))
        }
    }
}

/// Feature path resolved for cache lookup, diagnostics, and reading.
struct ResolvedFeaturePath {
    /// Path named by the macro attribute, joined to the manifest directory.
    requested_path: PathBuf,
    /// Canonical path when the file exists, used for reading and cache keys.
    canonical: Option<PathBuf>,
    /// Cache keys, canonical first when it differs from the requested path.
    keys: Vec<PathBuf>,
}

impl ResolvedFeaturePath {
    /// Resolve `path` against the caller-supplied manifest directory lookup.
    fn resolve(path: &Path, manifest_dir: Option<&Path>) -> Self {
        let requested_path = manifest_dir.map_or_else(|| PathBuf::from(path), |dir| dir.join(path));
        // std::fs::canonicalize stays here because a symlink target outside
        // the parent directory must still resolve, while capability
        // canonicalization rejects that escape. Diagnostics keep the request.
        let canonical = std::fs::canonicalize(&requested_path).ok();
        let keys = cache_keys(&requested_path, canonical.as_deref());
        Self {
            requested_path,
            canonical,
            keys,
        }
    }

    /// Path to read the admitted source from.
    fn read_path(&self) -> &Path { self.canonical.as_deref().unwrap_or(&self.requested_path) }
}

/// Read the admitted feature source, naming the requested path on failure.
fn read_feature_source_for(
    resolved: &ResolvedFeaturePath,
) -> Result<String, proc_macro2::TokenStream> {
    read_feature_source(resolved.read_path())
        .map_err(|err| read_diagnostic(&resolved.requested_path, &err))
}

/// Parse an admitted feature source, rewriting docstrings when required.
///
/// The authored text before any synthetic terminal line feed is the input to
/// the Examples validation and parse diagnostics. An unchanged source keeps
/// the first parse and the prepared text as its snapshot; only a genuine
/// annotation rewrite allocates and parses a derived buffer. A successfully
/// parsed feature has its raw Examples table spans validated before it is
/// cached, because the pinned parser truncates overlong rows.
fn parse_feature_source(
    requested_path: &Path,
    mut source: String,
) -> Result<Arc<FeatureEntry>, proc_macro2::TokenStream> {
    let edited_source = ensure_feature_terminal_lf(&mut source);
    let original_source = source.get(..edited_source).unwrap_or(source.as_str());
    let initial = Arc::new(
        parse_source_seam(source.as_str())
            .map_err(|err| parse_diagnostic(requested_path, original_source, &err))?,
    );
    let entry = match docstring::rewrite_source_if_needed(source.as_str(), &initial)
        .map_err(|err| docstring_diagnostic(requested_path, &err))?
    {
        None => {
            crate::validation::examples::validate_example_table_spans(&source, &initial)?;
            Arc::new(FeatureEntry::new(source, initial))
        }
        Some(rewritten) => {
            // Derived text is temporary; spans from this parse are interpreted
            // only against this derived text, never against authored offsets.
            let feature = Arc::new(
                parse_source_seam(&rewritten)
                    .map_err(|err| parse_diagnostic(requested_path, original_source, &err))?,
            );
            crate::validation::examples::validate_example_table_spans(&rewritten, &feature)?;
            Arc::new(FeatureEntry::new(rewritten, feature))
        }
    };
    Ok(entry)
}

/// Parse and load a feature file from the given path.
///
/// Emits a compile-time error (as tokens) when the feature path does not exist
/// or is not a regular file.
///
/// On parse errors, attempts to surface validation diagnostics for Examples
/// tables where possible. A successfully parsed feature still has its raw
/// Examples table spans validated before it is cached, because the pinned
/// parser truncates overlong rows; a substantiated Examples width mismatch
/// takes precedence over the parser diagnostic.
pub(crate) fn parse_and_load_feature(
    path: &Path,
) -> Result<Arc<FeatureEntry>, proc_macro2::TokenStream> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").ok().map(PathBuf::from);
    let resolved = ResolvedFeaturePath::resolve(path, manifest_dir.as_deref());
    if let Some(entry) = lookup_cached_feature(&resolved.keys) {
        // A hit under one alias registers the other keys explicitly, so a later
        // lookup after the file is removed still finds the shared snapshot.
        let _registration = register_feature_aliases(&resolved.keys, &entry);
        return Ok(entry);
    }

    if let Err(err) = validate_feature_file_exists(&resolved.requested_path) {
        return Err(error_to_tokens(&err));
    }

    let source = read_feature_source_for(&resolved)?;
    let entry = parse_feature_source(&resolved.requested_path, source)?;
    let _registration = register_feature_aliases(&resolved.keys, &entry);
    Ok(entry)
}
