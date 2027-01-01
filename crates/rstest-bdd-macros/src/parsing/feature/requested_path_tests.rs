//! Requested-path diagnostics when an alias resolves to another file.
//!
//! The loader canonicalises the requested path before reading, but errors
//! must still name the path the caller supplied so a diagnostic points at
//! the feature attribute rather than at the symlink target.

use super::*;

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
