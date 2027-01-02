//! Feature cache entry, parser seam and shared lookup helpers.
//!
//! Lookups take only the read lock and leave the cache unchanged. A hit under
//! one alias is registered under the remaining keys by an explicit write
//! command so later lookups after the file is removed still share one entry.
//!
//! The loader parses a feature source exactly once; the parsed AST is cached
//! with its source snapshot and lowered `DocString` metadata in
//! [`super::snapshot`]. Keeping the parse call behind this seam lets loader
//! tests count parses on the calling thread without touching the cache.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, RwLock},
};

use gherkin::{Feature, GherkinEnv};
use rstest_bdd_patterns::RwLockExt;

use super::snapshot::FeatureSnapshot;

/// Cache parsed features to avoid repeated filesystem IO.
///
/// Entries are shared by `Arc`, so aliases (canonical and requested paths)
/// retain one `FeatureSnapshot` rather than cloning it.
static FEATURE_CACHE: LazyLock<RwLock<HashMap<PathBuf, Arc<FeatureSnapshot>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Cache keys for one feature, canonical first when it differs.
pub(super) fn cache_keys(requested: &Path, canonical: Option<&Path>) -> Vec<PathBuf> {
    match canonical {
        Some(canonical) if canonical != requested => {
            vec![canonical.to_path_buf(), requested.to_path_buf()]
        }
        _ => vec![requested.to_path_buf()],
    }
}

/// Return the cached feature snapshot for the first matching alias key.
///
/// The lookup is read-only: it takes the read lock and never registers the
/// other alias keys. Call [`register_feature_aliases`] to record a hit under
/// every key.
pub(super) fn lookup_cached_feature(keys: &[PathBuf]) -> Option<Arc<FeatureSnapshot>> {
    // Recover from a poisoned lock: the cache only holds parsed features,
    // so a writer panicking mid-insert cannot leave it logically invalid.
    let cache = FEATURE_CACHE.read_ignoring_poison();
    keys.iter().find_map(|key| cache.get(key).cloned())
}

/// Outcome of registering a feature under its cache aliases.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct AliasRegistration {
    /// Number of cache keys inserted by this write.
    pub(super) inserted: usize,
}

/// Insert `entry` under every alias key, returning how many keys were newly
/// inserted.
///
/// Keys already present are left untouched, so a warm hit registers zero keys
/// without taking the write lock. The returned [`AliasRegistration`] makes
/// the write explicit to callers and tests.
pub(super) fn register_feature_aliases(
    keys: &[PathBuf],
    entry: &Arc<FeatureSnapshot>,
) -> AliasRegistration {
    let missing: Vec<PathBuf> = {
        // Recover from a poisoned lock: the cache only holds parsed features,
        // so a writer panicking mid-insert cannot leave it logically invalid.
        let cache = FEATURE_CACHE.read_ignoring_poison();
        keys.iter()
            .filter(|key| !cache.contains_key(key.as_path()))
            .cloned()
            .collect()
    };
    if missing.is_empty() {
        return AliasRegistration { inserted: 0 };
    }
    let mut cache = FEATURE_CACHE.write_ignoring_poison();
    let mut inserted = 0;
    for key in missing {
        if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry(key) {
            slot.insert(Arc::clone(entry));
            inserted += 1;
        }
    }
    AliasRegistration { inserted }
}

/// Parse `source` with the pinned `gherkin` environment.
///
/// `gherkin` appends a synthetic final line ending when `source` lacks one,
/// so the returned spans can reach one byte past the original text; callers
/// clamp source-derived ranges to the original length.
///
/// # Errors
///
/// Returns the parser's error when `source` is not valid Gherkin.
pub(super) fn parse_feature_source(source: &str) -> Result<Feature, gherkin::ParseError> {
    #[cfg(test)]
    PARSER_CALLS.with(|counter| counter.set(counter.get() + 1));
    Feature::parse(source, GherkinEnv::default())
}

// Parser calls made on the current thread, for loader tests.
#[cfg(test)]
thread_local! {
    /// Monotonic count reset by [`count_parser_calls`].
    static PARSER_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Run `body`, returning its result together with the number of times the
/// loader's parse seam was called on the calling thread.
///
/// Tests use this to prove the loader parses every feature source once,
/// annotated or not; the counter is per thread so parallel tests do not
/// observe each other's parses.
#[cfg(test)]
pub(crate) fn count_parser_calls<T>(body: impl FnOnce() -> T) -> (T, usize) {
    PARSER_CALLS.with(|counter| counter.set(0));
    let result = body();
    let calls = PARSER_CALLS.with(std::cell::Cell::get);
    (result, calls)
}
