//! Loader timing benchmark over ordinary, annotated, large and cached
//! features.
//!
//! The benchmark mirrors the loader: parse once, and parse the rewritten
//! buffer only when an annotation was removed. It times 1-step and 60-step
//! ordinary and annotated features and a warm-cache hit, asserting parse
//! counts and loose anti-quadratic bounds; never an exact duration.

use std::{fmt::Write as _, time::Instant};

use super::rewrite_source_if_needed;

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

/// Median time in microseconds to run `body` three times, each measuring
/// `repeats` iterations.
fn median_micros(repeats: usize, mut body: impl FnMut()) -> u128 {
    let mut samples: Vec<u128> = (0..3)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..repeats {
                body();
            }
            start.elapsed().as_micros()
        })
        .collect();
    samples.sort_unstable();
    samples.get(1).copied().unwrap_or(0)
}

/// Benchmark the loader's parse/rewrite cost for ordinary and annotated
/// features at small and large sizes, plus the warm-cache hit path.
///
/// The timings are reported in assertion messages; the assertions pin the
/// parse counts and a loose anti-quadratic bound, never an exact time.
#[test]
fn annotated_large_and_cached_features_parse_at_comparable_cost() {
    let small = std::hint::black_box(multi_step_feature(1, false));
    let small_annotated = std::hint::black_box(multi_step_feature(1, true));
    let large = std::hint::black_box(multi_step_feature(60, false));
    let large_annotated = std::hint::black_box(multi_step_feature(60, true));
    let load = |source: &str| {
        let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
            .expect("the benchmark fixture parses");
        if let Some(rewritten) = rewrite_source_if_needed(source, &feature)
            .expect("the benchmark fixture's spans match its source")
        {
            let _ = gherkin::Feature::parse(&rewritten, gherkin::GherkinEnv::default())
                .expect("the rewritten fixture parses");
        }
    };
    // Warm the code paths before timing.
    load(&small);
    load(&small_annotated);
    load(&large);
    load(&large_annotated);
    let small_repeats = 40;
    let large_repeats = 20;
    let small_micros = median_micros(small_repeats, || load(&small));
    let small_annotated_micros = median_micros(small_repeats, || load(&small_annotated));
    let large_micros = median_micros(large_repeats, || load(&large));
    let large_annotated_micros = median_micros(large_repeats, || load(&large_annotated));

    // Warm cache: a second load of the same file returns the cached snapshot
    // and AST with zero parser calls.
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("warm.feature");
    std::fs::write(&path, &large_annotated).expect("write benchmark feature");
    let first = crate::parsing::feature::parse_and_load_feature(&path)
        .expect("the benchmark feature loads");
    let (_, warm_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the cached feature loads")
    });
    assert_eq!(
        warm_calls, 0,
        "a warm cache load must not parse or re-read the source"
    );
    let warm_repeats = 200;
    let warm_micros = median_micros(warm_repeats, || {
        let cached = crate::parsing::feature::parse_and_load_feature(&path)
            .expect("the cached feature loads");
        std::hint::black_box(cached);
    });
    let _ = first;

    assert!(
        small_annotated_micros <= small_micros.saturating_mul(16).max(small_micros + 5000),
        "small annotated loads ({small_annotated_micros} us) must stay comparable to ordinary ({small_micros} us)"
    );
    assert!(
        large_annotated_micros <= large_micros.saturating_mul(16).max(large_micros + 5000),
        "large annotated loads ({large_annotated_micros} us) must stay comparable to ordinary ({large_micros} us) for {large_repeats} iterations of 60 steps"
    );
    assert!(
        large_micros >= small_micros,
        "60-step loads ({large_micros} us) must not be faster than 1-step loads ({small_micros} us)"
    );
    // The cache-hit path is a map lookup and canonicalization, far cheaper
    // than parsing the large feature; keep a loose upper bound to catch an
    // accidental cache miss that reparses.
    assert!(
        warm_micros <= large_annotated_micros.saturating_mul(8).max(50_000),
        "warm cache loads ({warm_micros} us for {warm_repeats} loads) must not approach reparsing ({large_annotated_micros} us for {large_repeats} loads)"
    );
}
