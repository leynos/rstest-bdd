//! Cache sharing tests for the macro feature loader.

use super::*;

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
    let first = parse_and_load_feature(&alias).expect("first parse");

    capability
        .remove_file("features/warm.feature")
        .expect("remove feature file");
    // A warm alias hit must answer from the cache even after removal: the
    // file is gone, so any disk access would fail instead of returning the
    // previously parsed AST.
    let warm = parse_and_load_feature(&canonical).expect("warm alias hit");
    assert!(
        std::sync::Arc::ptr_eq(&first, &warm),
        "the warm alias lookup after removal must return the cached AST"
    );
    assert_eq!(
        warm.name, "warm",
        "the cached AST must retain the parsed feature name"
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
        feature.name, "repaired",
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
