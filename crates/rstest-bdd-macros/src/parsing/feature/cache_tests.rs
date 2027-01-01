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
