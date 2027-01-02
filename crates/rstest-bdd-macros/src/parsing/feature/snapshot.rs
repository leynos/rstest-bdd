//! Loaded feature snapshots and the loader entry point.
//!
//! [`parse_and_load_feature`] resolves a requested feature path, reads the
//! source through the bounded admission reader, appends a synthetic terminal
//! line feed when absent, parses once, and lowers every `DocString` from that
//! same snapshot. The cached [`FeatureSnapshot`] keeps the parsed AST, the
//! exact source its spans refer to, and the lowered `DocString` metadata
//! together, shared through `Arc` by every alias of the path, so a cache hit
//! re-reads and re-parses nothing.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gherkin::Feature;
use rstest_bdd_patterns::source::ensure_feature_terminal_lf;

use super::{
    ParsedDocString,
    cache::{
        cache_keys,
        lookup_cached_feature,
        parse_feature_source as parse_source_seam,
        register_feature_aliases,
    },
    docstring,
    io::{docstring_diagnostic, parse_diagnostic, read_diagnostic, read_feature_source},
};
use crate::utils::errors::error_to_tokens;

/// A parsed feature paired with the source it came from and the `DocString`
/// metadata lowered from that source.
///
/// Source-backed lowering (`DocString` annotations and opening locations) runs
/// once at load time against the bytes the parser read, and the snapshot keeps
/// the AST, the source and its lowered metadata together so the cache never
/// mixes a tree with a later file revision.
#[derive(Debug)]
pub(crate) struct FeatureSnapshot {
    /// The parsed feature, shared by every alias of the path.
    pub(crate) feature: Arc<Feature>,
    /// The text whose byte offsets every span in `feature` refers to.
    ///
    /// This is the admitted source with a terminal line feed ensured, the same
    /// text the parser read; spans never reach past it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "retained with the cache entry so adapters can reuse the \
                exact parsed text; tests assert hits reuse it"
        )
    )]
    source: String,
    /// Lowered `DocString` metadata keyed by the owning step's start offset.
    docstrings: std::collections::HashMap<usize, ParsedDocString>,
}

impl FeatureSnapshot {
    /// Pair a parsed feature with its source and lowered `DocString` metadata.
    fn new(
        source: String,
        feature: Feature,
        docstrings: std::collections::HashMap<usize, ParsedDocString>,
    ) -> Self {
        Self {
            feature: Arc::new(feature),
            source,
            docstrings,
        }
    }

    /// Build a snapshot around an already-parsed feature with no source-backed
    /// `DocString` metadata.
    ///
    /// Tests that synthesize a feature AST use this; every position is treated
    /// as unknown rather than resolved against empty source bytes.
    #[cfg(test)]
    pub(crate) fn synthetic(feature: Feature) -> Self {
        Self {
            feature: Arc::new(feature),
            source: String::new(),
            docstrings: std::collections::HashMap::new(),
        }
    }

    /// Borrow the parsed feature.
    pub(crate) fn feature(&self) -> &Feature { &self.feature }

    /// The exact text whose byte offsets `feature`'s spans refer to.
    ///
    /// This is the admitted source with a terminal line feed ensured. It is
    /// retained with the AST so adapters can reuse the same snapshot without
    /// re-reading.
    #[cfg(test)]
    pub(crate) fn source(&self) -> &str { &self.source }

    /// Recover lowered `DocString` metadata for `step`.
    pub(crate) fn docstring_for(&self, step: &gherkin::Step) -> Option<ParsedDocString> {
        self.docstrings.get(&step.span.start).cloned()
    }
}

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

/// Parse an admitted feature source and lower its `DocString`s.
///
/// The authored text before any synthetic terminal line feed is the input to
/// the Examples validation and parse diagnostics. The source is parsed once,
/// and every `DocString` is lowered from that same snapshot, so no annotation
/// rewrite or second parse is needed.
fn parse_feature_source(
    requested_path: &Path,
    mut source: String,
) -> Result<Arc<FeatureSnapshot>, proc_macro2::TokenStream> {
    let edited_source = ensure_feature_terminal_lf(&mut source);
    let original_source = source.get(..edited_source).unwrap_or(source.as_str());
    let feature = parse_source_seam(source.as_str())
        .map_err(|err| parse_diagnostic(requested_path, original_source, &err))?;
    let docstrings = docstring::lower_feature_docstrings(&feature, source.as_str())
        .map_err(|err| docstring_diagnostic(requested_path, &err))?;
    Ok(Arc::new(FeatureSnapshot::new(source, feature, docstrings)))
}

/// Parse and load a feature file from the given path.
///
/// Emits a compile-time error (as tokens) when the feature path does not exist
/// or is not a regular file.
///
/// On parse errors, attempts to surface validation diagnostics for Examples
/// tables where possible.
pub(crate) fn parse_and_load_feature(
    path: &Path,
) -> Result<Arc<FeatureSnapshot>, proc_macro2::TokenStream> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").ok().map(PathBuf::from);
    let resolved = ResolvedFeaturePath::resolve(path, manifest_dir.as_deref());
    if let Some(snapshot) = lookup_cached_feature(&resolved.keys) {
        // A hit under one alias registers the other keys explicitly, so a later
        // lookup after the file is removed still finds the shared snapshot.
        let _registration = register_feature_aliases(&resolved.keys, &snapshot);
        return Ok(snapshot);
    }

    if let Err(err) = validate_feature_file_exists(&resolved.requested_path) {
        return Err(error_to_tokens(&err));
    }

    let source = read_feature_source_for(&resolved)?;
    let snapshot = parse_feature_source(&resolved.requested_path, source)?;
    let _registration = register_feature_aliases(&resolved.keys, &snapshot);
    Ok(snapshot)
}
