//! Boundary reads of a filesystem root, which `open_parent` cannot split.
//!
//! A configuration symlink to `/` canonicalizes to a root with no final
//! component. The read must still go through the root's capability and
//! report the operating system's own refusal, as `std::fs::read_to_string`
//! did, rather than a synthetic `InvalidInput`.

use std::{fs, io, path::Path};

use super::read_to_string;

/// A filesystem root has no final component, so a read refuses it with the
/// operating system's own error rather than a synthetic `InvalidInput`.
///
/// A configuration symlink to `/` canonicalizes to the root, which
/// `open_parent` cannot split into a parent and a name. `std::fs::read_to_string`
/// opens the root and then reads it, so the refusal is the platform's own for
/// reading a directory.
#[test]
fn read_to_string_of_a_filesystem_root_keeps_the_baseline_refusal() {
    let baseline = fs::read_to_string("/").expect_err("a directory cannot be read as text");
    let error = read_to_string(Path::new("/"))
        .expect_err("the root cannot be read as text through the boundary");

    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a root read must keep the baseline's error kind: {error}"
    );
    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a root read must keep the baseline's raw code: {error}"
    );
    assert_eq!(
        error.to_string(),
        baseline.to_string(),
        "a root read must carry the baseline's message: {error}"
    );
}

/// A configuration symlink to the filesystem root keeps the baseline's refusal.
///
/// This is how a resolved root reaches [`read_to_string`] in production: a
/// Cargo configuration file that is a symbolic link to `/` canonicalizes to
/// the root before the read.
#[test]
fn read_to_string_of_a_link_to_the_root_keeps_the_baseline_refusal() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let link = directory.path().join("config.toml");
    std::os::unix::fs::symlink("/", &link)?;

    let baseline = fs::read_to_string(&link).expect_err("a directory cannot be read as text");
    let error =
        read_to_string(&link).expect_err("a link to the root cannot be read as text either");

    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a link to the root must keep the baseline's error kind: {error}"
    );
    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a link to the root must keep the baseline's raw code: {error}"
    );
    Ok(())
}
