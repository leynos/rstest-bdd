//! Loader-level tests: parse counts, lowering and cache reuse.
//!
//! These drive `parse_and_load_feature` through its parser-call seam, pinning
//! that an unchanged or annotated source parses exactly once, that the parsed
//! AST and lowered `DocString`s are cached, and that a cache hit reuses the
//! same snapshot and AST. Error-arm and diagnostic tests live in the `errors`
//! child; timing over the production loader lives in the `bench` child.
//!
//! Each test writes its fixture into a fresh temporary directory through a
//! `cap_std::fs_utf8::Dir` capability, so its canonical cache key is unique
//! and no test ever clears the process-wide feature cache under a concurrently
//! running test.

use self::loader_fixture::LoaderFixture;

#[test]
fn unparsable_source_reports_the_parser_error() {
    let error = gherkin::Feature::parse("not a feature", gherkin::GherkinEnv::default());
    assert!(
        error.is_err(),
        "a non-feature source must fail to parse before lowering"
    );
}

#[test]
fn an_unchanged_source_is_parsed_once() -> std::io::Result<()> {
    let fixture = LoaderFixture::new()?;
    let path = fixture.write(
        "ordinary.feature",
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
        ),
    )?;
    let (snapshot, calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(path.as_std_path())
            .expect("the ordinary feature loads")
    });
    assert_eq!(calls, 1, "an unchanged feature must be parsed exactly once");
    let Some(scenario) = snapshot.feature.scenarios.first() else {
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
    let lowered = snapshot
        .docstring_for(step)
        .expect("the step must carry lowered metadata");
    assert_eq!(
        lowered.content, "\nbody\n",
        "the lowered body matches the parser's bare body"
    );
    assert_eq!(lowered.annotation, None, "a bare fence has no annotation");
    Ok(())
}

#[test]
fn an_annotated_source_is_parsed_once_and_cached() -> std::io::Result<()> {
    let fixture = LoaderFixture::new()?;
    let path = fixture.write(
        "annotated.feature",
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
    )?;
    let (first_entry, first_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(path.as_std_path())
            .expect("the annotated feature loads")
    });
    assert_eq!(
        first_calls, 1,
        "an annotated source parses once and is lowered from the same snapshot"
    );
    let Some(scenario) = first_entry.feature.scenarios.first() else {
        panic!("the scenario must be present");
    };
    let Some(step) = scenario.steps.first() else {
        panic!("the step must be present");
    };
    // The cached AST is the unmodified parse: the annotation stays on the
    // first line, and lowering supplies the dedented bare body.
    assert_eq!(
        step.docstring.as_deref(),
        Some("json\n      {\n        \"a\": 1\n      }\n"),
        "the AST keeps the raw gherkin value"
    );
    let lowered = first_entry
        .docstring_for(step)
        .expect("the annotated step carries lowered metadata");
    assert_eq!(
        lowered.content, "\n{\n  \"a\": 1\n}\n",
        "the lowered body is the dedented bare form"
    );
    assert_eq!(
        lowered.annotation.as_deref(),
        Some("json"),
        "the opaque annotation is recovered from the opening suffix"
    );
    assert_eq!(
        lowered.source.map(|(line, _)| line),
        Some(4),
        "the opening fence is on the fourth line"
    );
    // The path lives in a fresh temporary directory, so no other test touches
    // this entry and the second load must hit the cache.
    let (second_entry, second_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(path.as_std_path())
            .expect("the cached feature loads")
    });
    assert_eq!(second_calls, 0, "a cache hit must not parse again");
    assert!(
        std::sync::Arc::ptr_eq(&first_entry, &second_entry),
        "a cache hit must reuse the same snapshot"
    );
    assert!(
        std::sync::Arc::ptr_eq(&first_entry.feature, &second_entry.feature),
        "a cache hit must reuse the first parse's AST"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn cache_aliases_share_one_snapshot_and_ast() -> std::io::Result<()> {
    let fixture = LoaderFixture::new()?;
    fixture.create_dir_all("targets")?;
    fixture.create_dir_all("links")?;
    let target = fixture.write(
        "targets/aliased.feature",
        concat!(
            "Feature: aliased\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
        ),
    )?;
    let link = fixture.path("links/aliased.feature");
    // `cap_std` has no symlink constructor, so this one call stays with std.
    std::os::unix::fs::symlink(target.as_std_path(), link.as_std_path())?;

    // Load through the symlink first, so the entry is cached under the
    // canonical target plus the link spelling.
    let (first, first_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(link.as_std_path())
            .expect("linked feature loads")
    });
    assert_eq!(first_calls, 1, "the first load of an alias parses once");
    // Remove the target to prove the canonical spelling hits the cache
    // without validating or re-reading the file.
    fixture.remove_file("targets/aliased.feature")?;
    let (second, second_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(target.as_std_path())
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
    Ok(())
}

#[path = "loader_bench.rs"]
mod bench;
#[path = "loader_errors.rs"]
mod errors;
#[path = "loader_followers.rs"]
mod followers;
#[path = "loader_fixture.rs"]
mod loader_fixture;
