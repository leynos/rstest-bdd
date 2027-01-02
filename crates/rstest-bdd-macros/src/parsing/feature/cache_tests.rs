//! Cache sharing tests for the macro feature loader.

use super::{
    super::cache::{cache_keys, lookup_cached_feature, register_feature_aliases},
    *,
};

#[test]
fn alias_paths_share_one_cached_arc() {
    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let dir = tempfile::tempdir().expect("create temp dir");
    let root = Utf8Path::from_path(dir.path()).expect("temporary directory is UTF-8");
    let capability = Dir::open_ambient_dir(root, ambient_authority()).expect("open temp dir");
    capability
        .create_dir("features")
        .expect("create features directory");
    capability
        .write(
            "features/alias.feature",
            "Feature: alias\nScenario: demo\n  Given step\n",
        )
        .expect("write feature");

    let alias = dir
        .path()
        .join("features")
        .join("..")
        .join("features")
        .join("alias.feature");
    let canonical = std::fs::canonicalize(&alias).expect("canonical path");
    assert_ne!(
        alias, canonical,
        "the alias path must differ from its canonical form so the test exercises two cache keys"
    );

    let first = parse_and_load_feature(&alias).expect("first parse");
    let second = parse_and_load_feature(&canonical).expect("cached alias parse");
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "canonical and requested aliases must share one cache entry"
    );
    assert!(
        std::sync::Arc::ptr_eq(&first.feature, &second.feature),
        "canonical and requested aliases must share one AST allocation"
    );
}

#[test]
fn warm_alias_hit_survives_removing_the_feature_file() {
    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let dir = tempfile::tempdir().expect("create temp dir");
    let root = Utf8Path::from_path(dir.path()).expect("temporary directory is UTF-8");
    let capability = Dir::open_ambient_dir(root, ambient_authority()).expect("open temp dir");
    capability
        .create_dir("features")
        .expect("create features directory");
    capability
        .write(
            "features/warm.feature",
            "Feature: warm\nScenario: demo\n  Given step\n",
        )
        .expect("write feature");

    let alias = dir
        .path()
        .join("features")
        .join("..")
        .join("features")
        .join("warm.feature");
    let canonical = std::fs::canonicalize(&alias).expect("canonical path");
    let first = parse_and_load_feature(&canonical).expect("first parse");
    let keys = cache_keys(&alias, Some(&canonical));
    let registration = register_feature_aliases(&keys, &first);
    assert_eq!(
        registration.inserted, 1,
        "explicit alias registration must insert the missing alias key"
    );

    capability
        .remove_file("features/warm.feature")
        .expect("remove feature file");
    // A warm alias hit must answer from the cache even after removal: the
    // file is gone, so any disk access would fail instead of returning the
    // previously parsed AST.
    let warm = parse_and_load_feature(&alias).expect("warm alias hit");
    assert!(
        std::sync::Arc::ptr_eq(&first, &warm),
        "the warm alias lookup after removal must return the cached AST"
    );
    assert_eq!(
        warm.feature.name, "warm",
        "the cached AST must retain the parsed feature name"
    );
}

#[test]
fn lookup_leaves_cache_contents_unchanged() {
    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let dir = tempfile::tempdir().expect("create temp dir");
    let root = Utf8Path::from_path(dir.path()).expect("temporary directory is UTF-8");
    let capability = Dir::open_ambient_dir(root, ambient_authority()).expect("open temp dir");
    capability
        .create_dir("features")
        .expect("create features directory");
    capability
        .write(
            "features/lookup.feature",
            "Feature: lookup\nScenario: demo\n  Given step\n",
        )
        .expect("write feature");

    let alias = dir
        .path()
        .join("features")
        .join("..")
        .join("features")
        .join("lookup.feature");
    let canonical = std::fs::canonicalize(&alias).expect("canonical path");
    assert_ne!(
        alias, canonical,
        "the alias path must differ from its canonical form so the test exercises two cache keys"
    );

    let first = parse_and_load_feature(&canonical).expect("canonical parse");
    let keys = cache_keys(&alias, Some(&canonical));
    let before = lookup_cached_feature(std::slice::from_ref(&canonical))
        .expect("canonical entry must be cached after parsing");
    let hit =
        lookup_cached_feature(&keys).expect("lookup through the alias key list finds canonical");
    assert!(
        std::sync::Arc::ptr_eq(&first, &hit),
        "the lookup must return the cached AST without cloning it"
    );
    assert!(
        lookup_cached_feature(std::slice::from_ref(&alias)).is_none(),
        "the lookup must not register the missing alias key"
    );
    let after = lookup_cached_feature(std::slice::from_ref(&canonical))
        .expect("canonical entry must remain cached after the lookup");
    assert!(
        std::sync::Arc::ptr_eq(&before, &after),
        "the lookup must not replace the existing canonical entry"
    );
}

#[test]
fn canonical_load_then_alias_hit_registers_the_alias_key() {
    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let dir = tempfile::tempdir().expect("create temp dir");
    let root = Utf8Path::from_path(dir.path()).expect("temporary directory is UTF-8");
    let capability = Dir::open_ambient_dir(root, ambient_authority()).expect("open temp dir");
    capability
        .create_dir("features")
        .expect("create features directory");
    capability
        .write(
            "features/reverse.feature",
            "Feature: reverse\nScenario: demo\n  Given step\n",
        )
        .expect("write feature");

    let alias = dir
        .path()
        .join("features")
        .join("..")
        .join("features")
        .join("reverse.feature");
    let canonical = std::fs::canonicalize(&alias).expect("canonical path");
    assert_ne!(
        alias, canonical,
        "the alias path must differ from its canonical form so the test exercises two cache keys"
    );

    let first = parse_and_load_feature(&canonical).expect("canonical parse");
    // The alias lookup finds the canonical entry, which must also register
    // the alias key; without that, the post-removal lookup below misses.
    let alias_hit = parse_and_load_feature(&alias).expect("alias lookup hits canonical entry");
    assert!(
        std::sync::Arc::ptr_eq(&first, &alias_hit),
        "the alias lookup must return the cached AST"
    );

    capability
        .remove_file("features/reverse.feature")
        .expect("remove feature file");
    let after_removal =
        parse_and_load_feature(&alias).expect("alias key registered on the earlier cache hit");
    assert!(
        std::sync::Arc::ptr_eq(&first, &after_removal),
        "the alias key must serve the cached AST after the file is removed"
    );
}

#[test]
fn parse_failure_is_not_cached() {
    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let dir = tempfile::tempdir().expect("create temp dir");
    let root = Utf8Path::from_path(dir.path()).expect("temporary directory is UTF-8");
    let capability = Dir::open_ambient_dir(root, ambient_authority()).expect("open temp dir");
    let path = dir.path().join("retry.feature");
    capability
        .write("retry.feature", "not gherkin at all\n")
        .expect("write invalid feature");
    assert!(
        parse_and_load_feature(&path).is_err(),
        "the invalid fixture must fail to parse"
    );

    capability
        .write(
            "retry.feature",
            "Feature: repaired\nScenario: demo\n  Given step\n",
        )
        .expect("write repaired feature");
    // A failed load must not leave an entry under the path's cache keys, so
    // the repaired file parses instead of replaying the earlier failure.
    let feature = parse_and_load_feature(&path).expect("repaired feature parses");
    assert_eq!(
        feature.feature.name, "repaired",
        "the repaired file must be parsed after an earlier failure"
    );
}

#[test]
fn cache_keys_dedupe_a_canonical_requested_path() {
    let requested = std::path::PathBuf::from("/workspace/features/demo.feature");
    assert_eq!(
        cache_keys(&requested, Some(&requested)),
        vec![requested.clone()],
        "a requested path equal to its canonical path must produce one cache key"
    );
    let alias = std::path::PathBuf::from("/workspace/features/../features/demo.feature");
    assert_eq!(
        cache_keys(&alias, Some(&requested)),
        vec![requested, alias.clone()],
        "a canonical alias must be cached before the requested path"
    );
    assert_eq!(
        cache_keys(&alias, None),
        vec![alias],
        "a missing canonical path must fall back to the requested path"
    );
}

#[test]
fn missing_terminal_lf_is_appended_to_the_retained_source() {
    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let dir = tempfile::tempdir().expect("create temp dir");
    let root = Utf8Path::from_path(dir.path()).expect("temporary directory is UTF-8");
    let capability = Dir::open_ambient_dir(root, ambient_authority()).expect("open temp dir");
    let authored = "Feature: no lf\nScenario: demo\n  Given step";
    capability
        .write("no_lf.feature", authored)
        .expect("write feature without a final LF");
    let path = dir.path().join("no_lf.feature");

    let entry = parse_and_load_feature(&path).expect("feature without a final LF loads");
    assert_eq!(
        entry.source(),
        format!("{authored}\n"),
        "the retained snapshot must be the authored text plus one terminal LF"
    );
    assert!(
        entry.source().ends_with('\n'),
        "the retained snapshot must end with the synthetic terminal LF: {:?}",
        entry.source()
    );
    let Some(scenario) = entry.feature.scenarios.first() else {
        panic!("the scenario must be present");
    };
    let Some(step) = scenario.steps.first() else {
        panic!("the step must be present");
    };
    let source_len = entry.source().len();
    assert!(
        step.span.end <= source_len,
        "the last step span {} must fall within the retained {} bytes",
        step.span.end,
        source_len
    );
    assert!(
        entry.source().contains("  Given step"),
        "the retained snapshot must keep the authored step text: {:?}",
        entry.source()
    );
}
