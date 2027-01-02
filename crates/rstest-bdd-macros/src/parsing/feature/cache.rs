//! Shared cache of parsed feature ASTs keyed by requested and canonical paths.
//!
//! Lookups take only the read lock and leave the cache unchanged. A hit under
//! one alias is registered under the remaining keys by an explicit write
//! command so later lookups after the file is removed still share the AST.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, RwLock},
};

use gherkin::Feature;
use rstest_bdd_patterns::RwLockExt;

/// Cache parsed features to avoid repeated filesystem IO.
///
/// Entries are shared by `Arc`, so aliases (canonical and requested paths)
/// retain one `Feature` AST rather than cloning it.
static FEATURE_CACHE: LazyLock<RwLock<HashMap<PathBuf, Arc<Feature>>>> =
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

/// Return the cached parsed feature for the first matching alias key.
///
/// The lookup is read-only: it takes the read lock and never registers the
/// other alias keys. Call [`register_feature_aliases`] to record a hit under
/// every key.
pub(super) fn lookup_cached_feature(keys: &[PathBuf]) -> Option<Arc<Feature>> {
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

/// Insert `feature` under every alias key, returning how many keys were newly
/// inserted.
///
/// Keys already present are left untouched, so a warm hit registers zero keys
/// without taking the write lock. The returned [`AliasRegistration`] makes
/// the write explicit to callers and tests.
pub(super) fn register_feature_aliases(
    keys: &[PathBuf],
    feature: &Arc<Feature>,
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
            slot.insert(Arc::clone(feature));
            inserted += 1;
        }
    }
    AliasRegistration { inserted }
}
