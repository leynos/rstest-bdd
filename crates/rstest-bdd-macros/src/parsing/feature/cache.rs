//! Parser seam and test-only parser-call counter for feature loading.
//!
//! The loader parses a feature source exactly once; the parsed AST is cached
//! with its source snapshot in [`super::snapshot`]. Keeping the parse call
//! behind this seam lets loader tests count parses on the calling thread
//! without touching the cache.

use gherkin::{Feature, GherkinEnv};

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
