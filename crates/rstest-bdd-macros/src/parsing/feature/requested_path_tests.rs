//! Requested-path diagnostics when an alias resolves to another file.
//!
//! The loader canonicalizes the requested path before reading, but errors
//! must still name the path the caller supplied so a diagnostic points at
//! the feature attribute rather than at the symlink target.

use super::*;

/// Write `content` as `name` in `directory` through a directory capability.
fn write_fixture(
    directory: &std::path::Path,
    name: &str,
    content: &[u8],
) -> std::io::Result<std::path::PathBuf> {
    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let root = Utf8Path::from_path(directory).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "temporary directory path must be UTF-8",
        )
    })?;
    let capability = Dir::open_ambient_dir(root, ambient_authority())?;
    capability.write(name, content)?;
    Ok(directory.join(name))
}

/// Create a symlink `alias_name` in `features/` pointing at a target file
/// holding `target_content`, and return the alias path with its temp dir.
fn symlinked_feature(
    alias_name: &str,
    target_name: &str,
    target_content: &[u8],
) -> std::io::Result<(tempfile::TempDir, std::path::PathBuf)> {
    use std::os::unix::fs::symlink;

    use camino::Utf8Path;
    use cap_std::{ambient_authority, fs_utf8::Dir};

    let temp = tempfile::tempdir()?;
    let root = Utf8Path::from_path(temp.path()).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "temporary directory path must be UTF-8",
        )
    })?;
    let capability = Dir::open_ambient_dir(root, ambient_authority())?;
    capability.create_dir("targets")?;
    capability.write(Utf8Path::new("targets").join(target_name), target_content)?;
    capability.create_dir("features")?;
    let alias = temp.path().join("features").join(alias_name);
    // `cap_std` has no symlink constructor, so this one call stays with std.
    symlink(temp.path().join("targets").join(target_name), &alias)?;
    Ok((temp, alias))
}

#[test]
fn alias_parse_error_names_the_requested_path() -> std::io::Result<()> {
    let (_temp, alias) =
        symlinked_feature("aliased.feature", "target.feature", b"not gherkin at all\n")?;
    let Err(err) = parse_and_load_feature(&alias) else {
        panic!("the invalid symlink target must fail to parse");
    };
    let message = err.to_string();
    assert!(
        message.contains("aliased.feature"),
        "the diagnostic must name the requested alias: {message}"
    );
    assert!(
        !message.contains("target.feature"),
        "the diagnostic must not expose the canonical target path: {message}"
    );
    Ok(())
}

#[test]
fn oversized_read_error_names_the_requested_path_and_limit() -> std::io::Result<()> {
    use rstest_bdd_patterns::source::MAX_FEATURE_RAW_BYTES;

    let dir = tempfile::tempdir()?;
    let oversized_source = vec![b'a'; MAX_FEATURE_RAW_BYTES + 1];
    let oversized = write_fixture(dir.path(), "oversized.feature", &oversized_source)?;
    let Err(err) = parse_and_load_feature(&oversized) else {
        panic!("a feature over the raw cap must fail to load");
    };
    let message = err.to_string();
    let rendered_path = format!("{oversized:?}");
    let rendered_path = rendered_path.trim_matches('"');
    let expected_message = format!(
        "source is too large: {} bytes exceeds the raw limit {}",
        MAX_FEATURE_RAW_BYTES + 1,
        MAX_FEATURE_RAW_BYTES
    );
    assert!(
        message.contains("failed to parse feature file"),
        "the diagnostic must keep the parse prefix: {message}"
    );
    assert!(
        message.contains(rendered_path),
        "the loader diagnostic must name the requested path: {message}"
    );
    assert!(
        message.contains(&expected_message),
        "the loader diagnostic must report the raw cap: {message}"
    );
    Ok(())
}

#[test]
fn exact_cap_feature_is_admitted() -> std::io::Result<()> {
    use rstest_bdd_patterns::source::MAX_FEATURE_RAW_BYTES;

    let dir = tempfile::tempdir()?;
    let header = "Feature: exact\n  Scenario: s\n    Given a step\n";
    let mut source = String::from(header);
    source.push('#');
    let comment_len = MAX_FEATURE_RAW_BYTES - source.len() - 1;
    source.push_str(&"a".repeat(comment_len));
    source.push('\n');
    assert_eq!(
        source.len(),
        MAX_FEATURE_RAW_BYTES,
        "the padded feature must sit exactly at the inclusive raw cap"
    );
    let exact = write_fixture(dir.path(), "exact.feature", source.as_bytes())?;
    match parse_and_load_feature(&exact) {
        Ok(entry) => assert_eq!(
            entry.feature.scenarios.len(),
            1,
            "the exact-cap feature must parse to its one scenario"
        ),
        Err(tokens) => panic!("a feature at the inclusive cap must load: {tokens}"),
    }
    Ok(())
}

#[test]
fn alias_read_error_names_the_requested_path() -> std::io::Result<()> {
    let (_temp, alias) = symlinked_feature("unreadable.feature", "invalid.feature", b"\xff\xfe")?;
    let Err(err) = parse_and_load_feature(&alias) else {
        panic!("the malformed symlink target must fail to read");
    };
    let message = err.to_string();
    assert!(
        message.contains("unreadable.feature"),
        "the diagnostic must name the requested alias: {message}"
    );
    assert!(
        !message.contains("invalid.feature"),
        "the diagnostic must not expose the canonical target path: {message}"
    );
    Ok(())
}
