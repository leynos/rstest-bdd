//! Loader-level tests: parse counts, cache reuse, diagnostics and timing.
//!
//! These drive `parse_and_load_feature` through its parser-call seam and
//! the source rewrite adapter, pinning that an ordinary feature parses
//! once, an annotated one parses twice and is cached, and a missing
//! closer is never recovered from a later step.
//!
//! Each test writes its fixture into a fresh temporary directory, so its
//! canonical cache key is unique and no test ever clears the process-wide
//! feature cache under a concurrently running test.

use super::super::{StripError, rewrite_source_if_needed, strip_media_type_from_source};

#[test]
fn unparsable_source_reports_the_parser_error() {
    let error = strip_media_type_from_source("not a feature")
        .expect_err("an unparsable source must return the parser error");
    assert!(
        !error.to_string().is_empty(),
        "the parser error must carry a diagnostic: {error:?}"
    );
}

#[test]
fn an_unchanged_source_is_parsed_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("ordinary.feature");
    std::fs::write(
        &path,
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
        ),
    )
    .expect("write feature");
    let (feature, calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the ordinary feature loads")
    });
    assert_eq!(
        calls, 1,
        "an unchanged feature must be parsed exactly once, not reparsed after a no-op rewrite"
    );
    assert!(
        feature.source().contains("\"\"\"\n"),
        "an unchanged feature's snapshot keeps the authored bare fence: {:?}",
        feature.source()
    );
    let Some(scenario) = feature.feature.scenarios.first() else {
        panic!("the scenario must be present");
    };
    let Some(step) = scenario.steps.first() else {
        panic!("the step must be present");
    };
    assert_eq!(
        step.docstring.as_deref(),
        Some("\nbody\n"),
        "the bare body keeps its leading newline"
    );
}

#[test]
fn an_annotated_source_is_parsed_twice_and_cached() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("annotated.feature");
    std::fs::write(
        &path,
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"json\n",
            "      {\n",
            "        \"a\": 1\n",
            "      }\n",
            "      \"\"\"\n",
        ),
    )
    .expect("write feature");
    let (first_entry, first_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the annotated feature loads")
    });
    assert_eq!(
        first_calls, 2,
        "an annotated source parses once, rewrites, and parses again"
    );
    assert!(
        first_entry.source().contains("\"\"\"\n") && !first_entry.source().contains("\"\"\"json"),
        "the cached snapshot is the rewritten text the AST's spans refer to: {:?}",
        first_entry.source()
    );
    // The path lives in a fresh temporary directory, so no other test touches
    // this entry and the second load must hit the cache.
    let (second_entry, second_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the cached feature loads")
    });
    assert_eq!(second_calls, 0, "a cache hit must not parse again");
    assert!(
        std::sync::Arc::ptr_eq(&first_entry.feature, &second_entry.feature),
        "a cache hit must reuse the first parse's AST"
    );
    let Some(scenario) = first_entry.feature.scenarios.first() else {
        panic!("the scenario must be present");
    };
    let Some(step) = scenario.steps.first() else {
        panic!("the step must be present");
    };
    assert_eq!(
        step.docstring.as_deref(),
        Some("\n{\n  \"a\": 1\n}\n"),
        "the annotation is removed before gherkin dedents the body"
    );
}

#[test]
fn a_missing_closer_is_not_recovered_from_a_later_step() {
    // The first step's DocString is unclosed before the second step begins;
    // the parser itself refuses it, and no rewrite or repair may bridge the
    // step boundary to the second step's closing fence.
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      unclosed body\n",
        "    And another step\n",
        "      \"\"\"\n",
        "      other body\n",
        "      \"\"\"\n",
    );
    let error = strip_media_type_from_source(source)
        .expect_err("the unclosed annotated DocString must not parse");
    assert!(
        !error.to_string().is_empty(),
        "the parser error must carry a diagnostic: {error:?}"
    );
}

/// A fixture whose AST describes another source must surface the disagreement
/// rather than be treated as an annotation-free feature.
#[test]
fn a_step_span_beyond_the_source_is_reported_as_a_mismatch() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .expect("the fixture parses");
    let truncated = source
        .split("\"\"\"json")
        .next()
        .expect("the fixture has an annotated opener");
    let error = rewrite_source_if_needed(truncated, &feature)
        .expect_err("spans from another source must not be trusted silently");
    assert!(
        matches!(&error, StripError::LocateMismatch { .. }),
        "a span past the source end must report LocateMismatch, got {error:?}"
    );
}

/// A step whose AST reports a DocString, but whose bounded range is empty,
/// must report the disagreement instead of an empty result.
#[test]
fn an_ast_docstring_without_a_source_opener_is_reported_as_a_mismatch() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let mut feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .expect("the fixture parses");
    let step_end = feature
        .scenarios
        .first()
        .and_then(|scenario| scenario.steps.first())
        .map(|step| step.span.end)
        .expect("the fixture step must be present");
    let Some(scenario) = feature.scenarios.first_mut() else {
        panic!("the fixture scenario must be present");
    };
    scenario.span.end = step_end;
    let error = rewrite_source_if_needed(source, &feature)
        .expect_err("an AST DocString with no source opener is a mismatch");
    assert!(
        matches!(&error, StripError::LocateMismatch { .. }),
        "a missing opener must report LocateMismatch, got {error:?}"
    );
}

/// The loader's error-token boundary names the feature path and the reason.
#[test]
fn a_docstring_mismatch_reaches_the_diagnostic_boundary() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .expect("the fixture parses");
    let truncated = source
        .split("\"\"\"json")
        .next()
        .expect("the fixture has an annotated opener");
    let error =
        rewrite_source_if_needed(truncated, &feature).expect_err("the mismatched span must fail");
    let path = std::path::Path::new("mismatch.feature");
    let diagnostic = crate::parsing::feature::io::docstring_diagnostic(path, &error);
    let rendered = diagnostic.to_string();
    assert!(
        rendered.contains("failed to normalize DocString annotations")
            && rendered.contains("mismatch.feature"),
        "the diagnostic must name the path and the failure kind: {rendered}"
    );
}

/// Time one parse-and-rewrite of a feature `repeats` times, returning the
/// median of three runs in microseconds.
fn median_rewrite_micros(source: &str, repeats: usize) -> u128 {
    use std::time::Instant;
    let mut samples: Vec<u128> = (0..3)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..repeats {
                // Mirror the loader: parse once, and parse the rewritten
                // buffer only when an annotation was removed.
                let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
                    .expect("the benchmark fixture parses");
                if let Some(rewritten) = rewrite_source_if_needed(source, &feature)
                    .expect("the benchmark fixture's spans match its source")
                {
                    let _ = gherkin::Feature::parse(&rewritten, gherkin::GherkinEnv::default())
                        .expect("the rewritten fixture parses");
                }
            }
            start.elapsed().as_micros()
        })
        .collect();
    samples.sort_unstable();
    samples.get(1).copied().unwrap_or(0)
}

#[test]
fn annotated_and_ordinary_features_parse_at_comparable_cost() {
    let repeats = 200;
    let ordinary = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let annotated = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    // The loader benchmark: one parse for the ordinary feature, two for the
    // annotated one. The timings are printed for the execution record; the
    // assertion only guards against a quadratic or repeated-parse regression.
    let _ = median_rewrite_micros(ordinary, 20);
    let ordinary_micros = median_rewrite_micros(ordinary, repeats);
    let annotated_micros = median_rewrite_micros(annotated, repeats);
    // The figures are kept in the assertion so a regression message carries
    // the measured load times without writing to stdout in library tests.
    let ordinary_rewritten = rewrite_source_if_needed(
        ordinary,
        &gherkin::Feature::parse(ordinary, gherkin::GherkinEnv::default())
            .expect("the ordinary fixture parses"),
    )
    .expect("the ordinary fixture's spans match its source");
    let annotated_rewritten = rewrite_source_if_needed(
        annotated,
        &gherkin::Feature::parse(annotated, gherkin::GherkinEnv::default())
            .expect("the annotated fixture parses"),
    )
    .expect("the annotated fixture's spans match its source");
    assert_eq!(
        ordinary_rewritten, None,
        "an ordinary feature allocates no rewritten buffer"
    );
    assert_eq!(
        annotated_rewritten.as_deref(),
        Some(ordinary),
        "an annotated feature rewrites to the bare form"
    );
    // The timing bound is deliberately loose: a rewrite is one linear pass
    // and one re-parse, never an extra parse per step.
    assert!(
        annotated_micros
            <= ordinary_micros
                .saturating_mul(16)
                .max(ordinary_micros + 5000),
        "an annotated feature must not parse disproportionately more than an \
         ordinary one ({repeats} loads each): ordinary={ordinary_micros} us, \
         annotated={annotated_micros} us"
    );
}

/// Two spellings of the same path share one cache entry, so a cache hit
/// reuses the exact snapshot and AST without reading or parsing again.
#[test]
fn cache_aliases_share_one_snapshot_and_ast() {
    let dir = tempfile::tempdir().expect("temp dir");
    let nested = dir.path().join("nested");
    std::fs::create_dir(&nested).expect("nested directory");
    let path = dir.path().join("aliased.feature");
    std::fs::write(
        &path,
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"json\n",
            "      body\n",
            "      \"\"\"\n",
        ),
    )
    .expect("write feature");
    let alias = nested.join("..").join("aliased.feature");
    let (first, first_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the original path loads")
    });
    assert_eq!(
        first_calls, 2,
        "the first load parses once, rewrites, and parses the rewritten text once"
    );
    let (second, second_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&alias).expect("the alias path loads")
    });
    assert_eq!(
        second_calls, 0,
        "an alias of a cached path must not read or parse again"
    );
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "both aliases must share one snapshot and AST entry"
    );
    assert_eq!(
        first.source(),
        second.source(),
        "the shared entry carries one snapshot"
    );
    assert!(
        first.source().contains("\"\"\"\n") && !first.source().contains("\"\"\"json"),
        "the shared snapshot is the rewritten text the AST spans refer to: {:?}",
        first.source()
    );
}

#[path = "loader_bench.rs"]
mod bench;
#[path = "loader_followers.rs"]
mod followers;
