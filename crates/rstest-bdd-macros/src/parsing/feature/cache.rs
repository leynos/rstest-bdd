//! Feature cache entry, parser seam and test-only call counter.
//!
//! The loader parses a feature source at most once before deciding whether a
//! DocString annotation rewrite is needed. The cache retains the parsed AST
//! and the exact text its spans refer to, shared through `Arc` by every alias
//! of the path, so a cache hit re-reads and re-parses nothing.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, LazyLock, RwLock},
};

use gherkin::{Feature, GherkinEnv};

/// One loaded feature source: the final text that was parsed and its AST.
///
/// A cache hit reuses the same snapshot and AST for every alias of the path;
/// nothing is re-read or re-parsed.
#[derive(Debug)]
pub(crate) struct FeatureEntry {
    /// The text whose byte offsets every span in `feature` refers to. It is
    /// the original source when no annotation was rewritten, and the derived
    /// text when one was; editor spans are always reported against the
    /// original snapshot by the adapters that own it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "retained with the cache entry so a later shared-snapshot \
                consumer (#1138) can reuse the exact parsed text; tests \
                assert hits reuse it"
        )
    )]
    source: String,
    /// The parsed feature, shared by every alias of the path.
    pub(crate) feature: Arc<Feature>,
}

impl FeatureEntry {
    /// Pair a parsed feature with the exact text its spans refer to.
    pub(crate) fn new(source: String, feature: Arc<Feature>) -> Self { Self { source, feature } }

    /// The exact text whose byte offsets `feature`'s spans refer to.
    ///
    /// This is the original source when no rewrite occurred, and the derived
    /// source after an annotation was removed. It is retained with the AST so
    /// a cache hit can hand adapters the same snapshot without re-reading.
    #[cfg(test)]
    pub(crate) fn source(&self) -> &str { &self.source }
}

/// Cache parsed features to avoid repeated filesystem IO.
pub(super) static FEATURE_CACHE: LazyLock<RwLock<HashMap<PathBuf, Arc<FeatureEntry>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Parse `source` with the pinned `gherkin` environment.
///
/// Kept as a thin seam so tests can count parser calls.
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
/// Tests use this to prove the loader parses an unchanged source once and an
/// annotated source twice; the counter is per thread so parallel tests do not
/// observe each other's parses.
#[cfg(test)]
pub(crate) fn count_parser_calls<T>(body: impl FnOnce() -> T) -> (T, usize) {
    PARSER_CALLS.with(|counter| counter.set(0));
    let result = body();
    let calls = PARSER_CALLS.with(std::cell::Cell::get);
    (result, calls)
}
