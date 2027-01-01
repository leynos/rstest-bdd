//! Cached parsed features paired with the source they were parsed from.
//!
//! Source-backed lowering (`DocString` annotations and opening locations)
//! resolves byte offsets against the exact snapshot the parser read, so the
//! cache keeps the source and AST together and never rereads a file for an
//! older tree.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, RwLock},
};

use gherkin::{Feature, GherkinEnv, Step};
use rstest_bdd_patterns::RwLockExt;

use super::{ParsedDocString, docstring};
use crate::{
    parsing::feature::io::{parse_diagnostic, read_diagnostic, read_feature_source},
    utils::errors::error_to_tokens,
};

/// A parsed feature paired with the `DocString` metadata recovered from its
/// exact source snapshot.
///
/// Source-backed lowering (`DocString` annotations and opening locations) runs
/// once at load time against the bytes the parser read, and the snapshot keeps
/// the AST and its lowered metadata together so the cache never mixes a tree
/// with a later file revision.
#[derive(Debug, Clone)]
pub(crate) struct FeatureSnapshot {
    /// The parsed feature.
    pub(crate) feature: Feature,
    /// Lowered `DocString` metadata keyed by the owning step's start offset.
    docstrings: HashMap<usize, ParsedDocString>,
}

impl FeatureSnapshot {
    /// Wrap a parsed feature with the `DocString` metadata recovered from it.
    fn new(feature: Feature, docstrings: HashMap<usize, ParsedDocString>) -> Self {
        Self {
            feature,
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
            feature,
            docstrings: HashMap::new(),
        }
    }

    /// Borrow the parsed feature.
    pub(crate) fn feature(&self) -> &Feature { &self.feature }

    /// Recover lowered `DocString` metadata for `step`.
    pub(crate) fn docstring_for(&self, step: &Step) -> Option<ParsedDocString> {
        self.docstrings.get(&step.span.start).cloned()
    }
}

/// Cache parsed features and their sources to avoid repeated filesystem IO.
static FEATURE_CACHE: LazyLock<RwLock<HashMap<PathBuf, FeatureSnapshot>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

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

/// Parse and load a feature file from the given path.
///
/// Emits a compile-time error (as tokens) when the feature path does not exist
/// or is not a regular file.
///
/// On parse errors, attempts to surface validation diagnostics for Examples
/// tables where possible.
pub(crate) fn parse_and_load_feature(
    path: &Path,
) -> Result<FeatureSnapshot, proc_macro2::TokenStream> {
    let feature_path = std::env::var("CARGO_MANIFEST_DIR")
        .map_or_else(|_| PathBuf::from(path), |dir| PathBuf::from(dir).join(path));

    // Canonicalize for stable cache keys; missing files fall back to the joined path.
    let canonical = std::fs::canonicalize(&feature_path).ok();
    if let Some(snapshot) = {
        // Recover from a poisoned lock: the cache only holds parsed features,
        // so a writer panicking mid-insert cannot leave it logically invalid.
        let cache = FEATURE_CACHE.read_ignoring_poison();
        canonical
            .as_ref()
            .into_iter()
            .chain(std::iter::once(&feature_path))
            .find_map(|p| cache.get(p).cloned())
    } {
        return Ok(snapshot);
    }

    if let Err(err) = validate_feature_file_exists(&feature_path) {
        return Err(error_to_tokens(&err));
    }

    let resolved = canonical.as_deref().unwrap_or(&feature_path);
    let source =
        read_feature_source(resolved).map_err(|err| read_diagnostic(&feature_path, &err))?;
    let parsed_source = if source.ends_with('\n') {
        source.clone()
    } else {
        format!("{source}\n")
    };
    let feature = Feature::parse(&parsed_source, GherkinEnv::default())
        .map_err(|err| parse_diagnostic(&feature_path, &source, &err))?;
    let docstrings = docstring::lower_feature_docstrings(
        &feature,
        docstring::SourceSnapshot::new(&source, &parsed_source),
    )
    .map_err(|message| {
        error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), message))
    })?;
    let snapshot = FeatureSnapshot::new(feature, docstrings);

    let key = canonical.unwrap_or_else(|| feature_path.clone());
    // Recover from a poisoned lock: the cache only holds parsed features,
    // so a writer panicking mid-insert cannot leave it logically invalid.
    let mut cache = FEATURE_CACHE.write_ignoring_poison();
    cache.insert(key.clone(), snapshot.clone());
    if key != feature_path {
        cache.insert(feature_path.clone(), snapshot.clone());
    }

    Ok(snapshot)
}

#[cfg(test)]
pub(crate) fn clear_feature_cache() {
    // Recover from a poisoned lock: clearing discards the contents anyway.
    let mut guard = FEATURE_CACHE.write_ignoring_poison();
    guard.clear();
}
