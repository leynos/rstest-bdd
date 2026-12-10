//! Property tests for the resolver's agreement with the operating system.
//!
//! [`canonical_path`](super::canonical_path) exists because
//! `Dir::canonicalize` refuses absolute link targets and `..` above its own
//! root, while the walk must answer what `std::fs::canonicalize` answers. The
//! properties here generate path spellings over a small tree — including
//! symbolic links on Unix — and compare the two answers, including their error
//! kinds, so a resolver that collapses, follows or refuses differently from
//! the operating system is rejected rather than merely untested.

use std::{fs, io};

use proptest::prelude::*;

use super::canonical_path;

/// Segment spellings the properties compose into a path.
///
/// The set is small on purpose: the properties are about resolution, not about
/// name variety, and every combination must stay cheap enough for the default
/// case count.
const SEGMENTS: &[&str] = &["a", "b", "c", "file", "link", ".", ".."];

/// Turn a fallible fixture step into a property failure.
fn setup<T>(result: io::Result<T>) -> Result<T, TestCaseError> {
    result.map_err(|error| TestCaseError::fail(error.to_string()))
}

/// Build the tree the properties resolve against.
fn tree() -> io::Result<tempfile::TempDir> {
    let directory = tempfile::tempdir()?;
    fs::create_dir_all(directory.path().join("a/b"))?;
    fs::create_dir_all(directory.path().join("a/c"))?;
    fs::write(directory.path().join("a/file"), b"a")?;
    fs::write(directory.path().join("file"), b"root")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("b", directory.path().join("a/link"))?;
    Ok(directory)
}

proptest! {
    /// The resolver answers as the operating system for every spelling.
    ///
    /// A spelling the operating system resolves must resolve to the same
    /// identity; one it refuses must be refused with the same error kind. The
    /// comparison runs on Windows too, where it also pins the verbatim
    /// spelling the configuration roots inherit.
    #[test]
    fn resolver_agrees_with_the_operating_system(
        segments in proptest::collection::vec(proptest::sample::select(SEGMENTS), 0..=4),
    ) {
        let directory = setup(tree())?;
        let spelling = segments.join("/");
        let path = directory.path().join(&spelling);
        let expected = fs::canonicalize(&path);
        let actual = canonical_path(&path);
        match expected {
            Ok(expected) => {
                let actual = setup(actual)?;
                prop_assert_eq!(actual, expected);
            }
            Err(error) => {
                let actual = actual.expect_err(
                    "the resolver must refuse what the operating system refuses",
                );
                prop_assert_eq!(actual.kind(), error.kind());
            }
        }
    }

    /// Resolving an identity again gives the same identity.
    #[test]
    fn resolution_is_idempotent(
        segments in proptest::collection::vec(proptest::sample::select(SEGMENTS), 0..=4),
    ) {
        let directory = setup(tree())?;
        let spelling = segments.join("/");
        if let Ok(first) = canonical_path(&directory.path().join(&spelling)) {
            let second = setup(canonical_path(&first))?;
            prop_assert_eq!(second, first);
        }
    }
}
