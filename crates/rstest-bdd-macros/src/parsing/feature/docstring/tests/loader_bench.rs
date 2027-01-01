//! Loader timing benchmark over ordinary, annotated, large and cached
//! features.
//!
//! Every sample loads distinct feature files through the production
//! `parse_and_load_feature` so the measured cost is the real loader path:
//! one parse for an ordinary file, two for an annotated one, and none for a
//! warm cache hit. The assertions pin the parser call counts and loose
//! annotated-versus-ordinary comparability bounds at each size, never an exact
//! duration; cost growth between the two sizes is not asserted.

use std::{fmt::Write as _, time::Instant};

/// Build a feature with `steps` steps, each carrying a DocString, optionally
/// media-type annotated.
fn multi_step_feature(steps: usize, annotated: bool) -> String {
    let fence = if annotated { "\"\"\"json" } else { "\"\"\"" };
    let mut source = String::from("Feature: generated\n  Scenario: s\n");
    for index in 0..steps {
        let _ = writeln!(
            source,
            "    Given step {index}\n      {fence}\n      body {index}\n      \"\"\""
        );
    }
    source
}

/// Write `count` distinct copies of `source` under `prefix` so every load in
/// one sample is a cache miss.
fn write_copies(
    dir: &tempfile::TempDir,
    prefix: &str,
    source: &str,
    count: usize,
) -> Vec<std::path::PathBuf> {
    (0..count)
        .map(|index| {
            let path = dir.path().join(format!("{prefix}-{index}.feature"));
            std::fs::write(&path, source).expect("write benchmark feature");
            path
        })
        .collect()
}

/// Median time in microseconds to load `repeats` fresh files of `source`
/// through the production loader, paired with the parser calls of the last
/// sample.
fn median_load_micros(
    dir: &tempfile::TempDir,
    prefix: &str,
    source: &str,
    repeats: usize,
) -> (u128, usize) {
    let mut samples = Vec::with_capacity(3);
    let mut calls_seen = 0usize;
    for sample in 0..3 {
        let paths = write_copies(dir, &format!("{prefix}-{sample}"), source, repeats);
        let start = Instant::now();
        let ((), calls) = crate::parsing::feature::count_parser_calls(|| {
            for path in &paths {
                let entry = crate::parsing::feature::parse_and_load_feature(path)
                    .expect("the benchmark fixture loads");
                std::hint::black_box(entry);
            }
        });
        samples.push(start.elapsed().as_micros());
        calls_seen = calls;
    }
    samples.sort_unstable();
    (samples.get(1).copied().unwrap_or(0), calls_seen)
}

/// Benchmark the loader's parse/rewrite cost for ordinary and annotated
/// features at small and large sizes, plus the warm-cache hit path.
///
/// The timings are reported in assertion messages; the assertions pin the
/// parse counts and a loose annotated-versus-ordinary comparability bound at
/// each size, never an exact time, and do not assert cost growth between sizes.
#[test]
fn annotated_large_and_cached_features_parse_at_comparable_cost() {
    let small = multi_step_feature(1, false);
    let small_annotated = multi_step_feature(1, true);
    let large = multi_step_feature(60, false);
    let large_annotated = multi_step_feature(60, true);
    let dir = tempfile::tempdir().expect("temp dir");
    // Warm the loader's code paths before timing.
    let _ = median_load_micros(&dir, "warm", &small, 1);
    let small_repeats = 40;
    let large_repeats = 20;
    let (small_micros, small_calls) = median_load_micros(&dir, "small", &small, small_repeats);
    let (small_annotated_micros, small_annotated_calls) =
        median_load_micros(&dir, "small-annotated", &small_annotated, small_repeats);
    let (large_micros, large_calls) = median_load_micros(&dir, "large", &large, large_repeats);
    let (large_annotated_micros, large_annotated_calls) =
        median_load_micros(&dir, "large-annotated", &large_annotated, large_repeats);
    assert_eq!(
        small_calls, small_repeats,
        "a small ordinary feature loads with one parse each"
    );
    assert_eq!(
        small_annotated_calls,
        small_repeats * 2,
        "a small annotated feature loads with one parse, one rewrite and one re-parse each"
    );
    assert_eq!(
        large_calls, large_repeats,
        "a large ordinary feature loads with one parse each"
    );
    assert_eq!(
        large_annotated_calls,
        large_repeats * 2,
        "a large annotated feature loads with one parse, one rewrite and one re-parse each"
    );

    // Warm cache: a second load of the same file returns the cached snapshot
    // and AST with zero parser calls.
    let path = dir.path().join("warm-cache.feature");
    std::fs::write(&path, &large_annotated).expect("write benchmark feature");
    let first = crate::parsing::feature::parse_and_load_feature(&path)
        .expect("the benchmark feature loads");
    let (second, warm_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the cached feature loads")
    });
    assert_eq!(
        warm_calls, 0,
        "a warm cache load must not parse or re-read the source"
    );
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "a warm cache load must reuse the cached entry"
    );

    assert!(
        small_annotated_micros <= small_micros.saturating_mul(16).max(small_micros + 5000),
        "small annotated loads ({small_annotated_micros} us) must stay comparable to ordinary ({small_micros} us) for {small_repeats} loads"
    );
    assert!(
        large_annotated_micros <= large_micros.saturating_mul(16).max(large_micros + 5000),
        "large annotated loads ({large_annotated_micros} us) must stay comparable to ordinary ({large_micros} us) for {large_repeats} iterations of 60 steps"
    );
}
