//! Creation cases for [`create_dir_all`](super::create_dir_all).
//!
//! The boundary creates the stamp's directory before writing into it. These
//! cases pin that creation walks the path's components in order beneath the
//! volume capability: an existing chain is extended, a missing component
//! before `..` is created first, and a file in the way keeps the operating
//! system's refusal.

use std::{fs, io};

use super::create_dir_all;

/// Creating a tree opens the directory that was created.
#[test]
fn create_dir_all_opens_what_it_created() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let nested = directory.path().join("a/b/c");
    let capability = create_dir_all(&nested)?;
    capability.write("probe", b"written")?;

    assert_eq!(
        fs::read(nested.join("probe"))?,
        b"written",
        "the returned capability must name the created directory"
    );
    Ok(())
}

/// Creation builds below the nearest directory that already opens.
///
/// A partially existing chain is the case the ancestor walk exists for: the
/// handle is opened once above the missing components and every later step is
/// relative to it.
#[test]
fn create_dir_all_builds_below_the_nearest_existing_ancestor() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    fs::create_dir(directory.path().join("a"))?;
    let capability = create_dir_all(&directory.path().join("a/b/c"))?;
    capability.write("probe", b"written")?;

    assert_eq!(
        fs::read(directory.path().join("a/b/c/probe"))?,
        b"written",
        "the chain below the existing ancestor must be created"
    );
    Ok(())
}

/// A missing component before `..` is created in order.
///
/// `std::fs::create_dir_all` creates `missing` before it steps to the parent,
/// so `missing/../stamp` creates both. An ancestor search that stops at the
/// final `..` would refuse the path instead.
#[test]
fn create_dir_all_creates_a_component_before_a_parent_step() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let capability = create_dir_all(&directory.path().join("missing/../stamp"))?;
    capability.write("probe", b"written")?;

    // Windows normalizes `.` and `..` lexically before the filesystem sees
    // them, so its baseline never creates the component before `..`. Unix
    // resolves in order, and this walk matches it there.
    #[cfg(unix)]
    assert!(
        directory.path().join("missing").is_dir(),
        "the component before `..` must be created"
    );
    assert_eq!(
        fs::read(directory.path().join("stamp/probe"))?,
        b"written",
        "the directory after the parent step must be the one returned"
    );
    Ok(())
}

/// A file in the way is a refusal, not a silently skipped component.
#[test]
fn create_dir_all_refuses_a_file_in_the_way() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    fs::write(directory.path().join("blocked"), b"x")?;
    let error = create_dir_all(&directory.path().join("blocked/sub"))
        .expect_err("a file cannot hold a directory");

    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "a blocking file must keep the operating system's refusal: {error}"
    );
    Ok(())
}

/// A symlinked component is followed to the directory it names.
///
/// `std::fs::create_dir_all` follows a link component; a capability refuses
/// an absolute target, so the boundary must resolve it before creating below
/// it.
#[cfg(unix)]
#[test]
fn create_dir_all_follows_a_symlinked_component() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let real = directory.path().join("real");
    fs::create_dir(&real)?;
    std::os::unix::fs::symlink(&real, directory.path().join("link"))?;

    let capability = create_dir_all(&directory.path().join("link/stamp"))?;
    capability.write("probe", b"written")?;

    assert_eq!(
        fs::read(real.join("stamp/probe"))?,
        b"written",
        "the stamp must be created below the link's target"
    );
    Ok(())
}

/// A parent step after a link steps from the link's target.
///
/// With `link -> nested/deeper`, `link/..` names `nested`; a lexical pop would
/// name the link's own directory and publish the stamp in the wrong place.
#[cfg(unix)]
#[test]
fn create_dir_all_applies_a_parent_step_from_the_link_target() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    fs::create_dir_all(directory.path().join("nested/deeper"))?;
    std::os::unix::fs::symlink("nested/deeper", directory.path().join("link"))?;

    let capability = create_dir_all(&directory.path().join("link/../stamp"))?;
    capability.write("probe", b"written")?;

    assert!(
        directory.path().join("nested/stamp/probe").is_file(),
        "the parent of the link's target must hold the stamp"
    );
    assert!(
        !directory.path().join("stamp").exists(),
        "a lexical pop would create the stamp beside the link"
    );
    Ok(())
}
