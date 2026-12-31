//! Cache sharing tests for the macro feature loader.

use super::*;

#[test]
fn alias_paths_share_one_cached_arc() {
    use std::io::Write;

    use tempfile::NamedTempFile;
    super::clear_feature_cache();
    let mut tf = NamedTempFile::new().expect("create temp feature");
    write!(tf, "Feature: alias\nScenario: demo\n  Given step\n").expect("write feature");
    let path = tf.path().to_path_buf();
    let canonical = std::fs::canonicalize(&path).expect("canonical path");
    let first = parse_and_load_feature(&path).expect("first parse");
    let second = parse_and_load_feature(&canonical).expect("cached alias parse");
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "canonical and requested aliases must share one AST allocation"
    );
}
