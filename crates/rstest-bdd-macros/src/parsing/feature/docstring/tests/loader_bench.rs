//! Loader timing benchmark over ordinary, annotated, large and cached
//! features.
//!
//! Every sample loads distinct feature files through the production
//! `parse_and_load_feature` so the measured cost is the real loader path:
//! one parse for an ordinary file, two for an annotated one, and none for a
//! warm cache hit. The assertions pin the parser call counts and loose
//! annotated-versus-ordinary comparability bounds at each size, never an exact
//! duration; cost growth between the two sizes is not asserted.
//!
//! The ignored `benchmark_docstring_load` test times the production parse seam
//! and annotation rewrite with no file I/O, so a cold parse and normalization
//! can be reported separately from the warm cache.

use std::{fmt::Write as _, io::Write as _, time::Instant};

use camino::Utf8PathBuf;

use super::loader_fixture::LoaderFixture;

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
    fixture: &LoaderFixture,
    prefix: &str,
    source: &str,
    count: usize,
) -> std::io::Result<Vec<Utf8PathBuf>> {
    (0..count)
        .map(|index| fixture.write(&format!("{prefix}-{index}.feature"), source))
        .collect()
}

/// Loader failure that ended a benchmark sample: either the fixture could not
/// be written or the production loader rejected a feature.
#[derive(Debug)]
enum LoaderBenchError {
    /// Writing a fixture file failed.
    Io(std::io::Error),
    /// Parsing a fixture feature failed.
    Load(proc_macro2::TokenStream),
}

impl From<std::io::Error> for LoaderBenchError {
    fn from(error: std::io::Error) -> Self { Self::Io(error) }
}

impl std::fmt::Display for LoaderBenchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "writing a loader benchmark fixture failed: {error}"),
            Self::Load(error) => write!(f, "the loader rejected a benchmark fixture: {error}"),
        }
    }
}

impl std::error::Error for LoaderBenchError {}

/// Median time in microseconds to load `repeats` fresh files of `source`
/// through the production loader, paired with the parser calls of the last
/// sample.
fn median_load_micros(
    fixture: &LoaderFixture,
    prefix: &str,
    source: &str,
    repeats: usize,
) -> Result<(u128, usize), LoaderBenchError> {
    let mut samples = Vec::with_capacity(3);
    let mut calls_seen = 0usize;
    for sample in 0..3 {
        let paths = write_copies(fixture, &format!("{prefix}-{sample}"), source, repeats)?;
        let start = Instant::now();
        let (loaded, calls) = crate::parsing::feature::count_parser_calls(|| {
            let mut last = None;
            for path in &paths {
                last = Some(crate::parsing::feature::parse_and_load_feature(
                    path.as_std_path(),
                )?);
            }
            Ok::<_, proc_macro2::TokenStream>(last)
        });
        std::hint::black_box(loaded.map_err(LoaderBenchError::Load)?);
        samples.push(start.elapsed().as_micros());
        calls_seen = calls;
    }
    samples.sort_unstable();
    Ok((samples.get(1).copied().unwrap_or(0), calls_seen))
}

/// Benchmark the loader's parse/rewrite cost for ordinary and annotated
/// features at small and large sizes, plus the warm-cache hit path.
///
/// The timings are reported in assertion messages; the assertions pin the
/// parse counts and a loose annotated-versus-ordinary comparability bound at
/// each size, never an exact time, and do not assert cost growth between sizes.
#[test]
fn annotated_large_and_cached_features_parse_at_comparable_cost()
-> Result<(), Box<dyn std::error::Error>> {
    let small = multi_step_feature(1, false);
    let small_annotated = multi_step_feature(1, true);
    let large = multi_step_feature(60, false);
    let large_annotated = multi_step_feature(60, true);
    let fixture = LoaderFixture::new()?;
    // Warm the loader's code paths before timing.
    let _ = median_load_micros(&fixture, "warm", &small, 1)?;
    let small_repeats = 40;
    let large_repeats = 20;
    let (small_micros, small_calls) = median_load_micros(&fixture, "small", &small, small_repeats)?;
    let (small_annotated_micros, small_annotated_calls) =
        median_load_micros(&fixture, "small-annotated", &small_annotated, small_repeats)?;
    let (large_micros, large_calls) = median_load_micros(&fixture, "large", &large, large_repeats)?;
    let (large_annotated_micros, large_annotated_calls) =
        median_load_micros(&fixture, "large-annotated", &large_annotated, large_repeats)?;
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
    let path = fixture.write("warm-cache.feature", &large_annotated)?;
    let first = crate::parsing::feature::parse_and_load_feature(path.as_std_path())
        .map_err(LoaderBenchError::Load)?;
    let (second, warm_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(path.as_std_path())
            .map_err(LoaderBenchError::Load)
    });
    let second = second?;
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
    Ok(())
}

/// One fixture for the in-memory benchmark: its name, source, and load count.
struct ColdFixture {
    /// Label printed with the timing.
    name: &'static str,
    /// The generated feature source.
    source: String,
    /// Loads timed in each sample.
    repeats: usize,
}

/// The four benchmarks: small and large ordinary and annotated fixtures.
fn cold_fixtures() -> [ColdFixture; 4] {
    [
        ColdFixture {
            name: "small",
            source: multi_step_feature(1, false),
            repeats: 200,
        },
        ColdFixture {
            name: "small-annotated",
            source: multi_step_feature(1, true),
            repeats: 200,
        },
        ColdFixture {
            name: "large",
            source: multi_step_feature(60, false),
            repeats: 40,
        },
        ColdFixture {
            name: "large-annotated",
            source: multi_step_feature(60, true),
            repeats: 40,
        },
    ]
}

/// Median microseconds for `fixture.repeats` cold loads, or the first error.
fn median_cold_micros(fixture: &ColdFixture) -> Result<u128, Box<dyn std::error::Error>> {
    let mut samples = Vec::with_capacity(5);
    for _ in 0..5 {
        let start = Instant::now();
        for _ in 0..fixture.repeats {
            std::hint::black_box(parse_and_normalize(&fixture.source)?);
        }
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    Ok(samples.get(2).copied().unwrap_or(0))
}

/// Time the loader's in-memory parse and normalization work without file I/O.
///
/// Run with `cargo test --release -p rstest-bdd-macros --lib --all-features
/// benchmark_docstring_load -- --ignored --nocapture`. Each fixture is built
/// once and read once; the timed sample calls the production parse seam and
/// `rewrite_source_if_needed` on the pre-read string, so file I/O stays outside
/// the measurement and the cold path is separate from the warm cache.
#[test]
#[ignore = "release benchmark; run explicitly with --ignored --nocapture"]
fn benchmark_docstring_load() -> Result<(), Box<dyn std::error::Error>> {
    let fixtures = cold_fixtures();
    // Warm the parser and scanner paths before timing.
    if let Some(first) = fixtures.first() {
        let _ = parse_and_normalize(&first.source)?;
    }
    // The crate denies the print macros, so write the report through the
    // fallible I/O trait instead; a benchmark exists to report timings.
    let mut report = std::io::stdout().lock();
    for fixture in &fixtures {
        let micros = median_cold_micros(fixture)?;
        writeln!(
            report,
            "parse+normalize {}: median {micros} us for {} loads",
            fixture.name, fixture.repeats
        )?;
    }
    Ok(())
}

/// One cold loader pass over `source` without file I/O: the production first
/// parse, annotation scan and rewrite, and a second parse only on a rewrite.
fn parse_and_normalize(source: &str) -> Result<usize, Box<dyn std::error::Error>> {
    let first = crate::parsing::feature::cache::parse_feature_source(source)?;
    let entry_len =
        match crate::parsing::feature::docstring::rewrite_source_if_needed(source, &first)? {
            None => {
                std::hint::black_box(&first);
                source.len()
            }
            Some(rewritten) => {
                let second = crate::parsing::feature::cache::parse_feature_source(&rewritten)?;
                std::hint::black_box(&second);
                rewritten.len()
            }
        };
    Ok(entry_len)
}
