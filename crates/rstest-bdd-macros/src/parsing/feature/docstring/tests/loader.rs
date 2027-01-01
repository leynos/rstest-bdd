//! Loader-level tests: parse counts and cache reuse.
//!
//! These drive `parse_and_load_feature` through its parser-call seam,
//! pinning that an unchanged source parses once and is cached, an annotated
//! source parses twice and is cached, and a cache hit reuses the same entry.
//! Error-arm and diagnostic tests live in the `errors` child; timing over the
//! production loader lives in the `bench` child.
//!
//! Each test writes its fixture into a fresh temporary directory, so its
//! canonical cache key is unique and no test ever clears the process-wide
//! feature cache under a concurrently running test.

use super::super::strip_media_type_from_source;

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

#[cfg(unix)]
#[test]
fn cache_aliases_share_one_snapshot_and_ast() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().expect("temp dir");
    let targets = dir.path().join("targets");
    let links = dir.path().join("links");
    std::fs::create_dir_all(&targets).expect("create target dir");
    std::fs::create_dir_all(&links).expect("create link dir");
    let target = targets.join("aliased.feature");
    std::fs::write(
        &target,
        concat!(
            "Feature: aliased\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
        ),
    )
    .expect("write feature");
    let link = links.join("aliased.feature");
    symlink(&target, &link).expect("create symlink");

    // Load through the symlink first, so the entry is cached under the
    // canonical target plus the link spelling.
    let (first, first_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&link).expect("linked feature loads")
    });
    assert_eq!(first_calls, 1, "the first load of an alias parses once");
    // Remove the target to prove the canonical spelling hits the cache
    // without validating or re-reading the file.
    std::fs::remove_file(&target).expect("remove the target after caching");
    let (second, second_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&target)
            .expect("the canonical alias hits the cache")
    });
    assert_eq!(
        second_calls, 0,
        "the canonical spelling of a cached alias must not parse again"
    );
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "both aliases must share one cache entry"
    );
    assert!(
        std::sync::Arc::ptr_eq(&first.feature, &second.feature),
        "both aliases must share one parsed AST"
    );
    assert_eq!(
        first.source(),
        second.source(),
        "both aliases must share one source snapshot"
    );
}

#[path = "loader_bench.rs"]
mod bench;
#[path = "loader_errors.rs"]
mod errors;
#[path = "loader_followers.rs"]
mod followers;
