//! Unit tests for the module's capability boundary.
//!
//! The cases pin the behaviour the rest of `preparation` relies on: a
//! capability opens exactly what the operating system would open, a parent
//! lookup reports absence rather than a wrong root, a regular file is not a
//! directory, and canonicalization agrees with [`std::fs::canonicalize`] —
//! including absolute link targets the `cap_std` resolver refuses, and a link
//! loop that has to terminate.

// These are consumed only by the Unix-only cases; a Windows build with
// `-D warnings` refuses an import nothing there uses.
#[cfg(unix)]
use std::path::PathBuf;
use std::{fs, io, path::Path};

#[cfg(unix)]
use super::{MAX_SYMLINK_TRAVERSALS, metadata, read_to_string};
use super::{canonical_path, create_dir_all, open_dir, open_parent};

/// A plain tree canonicalizes to what the operating system reports.
///
/// Both platforms are compared. Unix returns the ordinary spelling; Windows
/// returns the verbatim (`\\?\`) form, which the helper reproduces. A
/// difference would change the configuration-root spelling that reaches the
/// digest and break stamps written before the capability conversion.
#[test]
fn a_canonical_path_matches_the_operating_system() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let nested = directory.path().join("a/b");
    fs::create_dir_all(&nested)?;

    assert_eq!(
        canonical_path(&nested)?,
        fs::canonicalize(&nested)?,
        "the helper must agree with the operating system for a plain directory"
    );
    Ok(())
}

/// `.` and `..` are collapsed rather than kept as components.
#[test]
fn dot_and_dot_dot_are_collapsed() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let nested = directory.path().join("a/b");
    fs::create_dir_all(&nested)?;
    let with_steps = directory.path().join("a/./b/../b");
    let expected = canonical_path(&nested)?;

    assert_eq!(
        canonical_path(&with_steps)?,
        expected,
        "a path with `.` and `..` must resolve to the same identity"
    );
    Ok(())
}

/// Assert that `operation` refuses because the path it names is absent.
///
/// The resolver and the parent lookup must both report absence rather than a
/// read fault. Their queries differ only in which operation resolves the path,
/// so the assertion is shared rather than repeated in each case.
fn assert_absent<T>(operation: impl FnOnce() -> io::Result<T>) {
    let Err(error) = operation() else {
        panic!("an absent path must not resolve");
    };
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "absence must stay distinguishable from a permission fault: {error}"
    );
}

/// A missing final component is a read fault, as canonicalization reports it.
#[test]
fn a_missing_component_is_not_found() {
    let directory = tempfile::tempdir().expect("temp dir");
    assert_absent(|| canonical_path(&directory.path().join("absent")));
}

/// An empty path is absent, as canonicalization has always reported it.
#[test]
fn an_empty_path_is_not_found() { assert_absent(|| canonical_path(Path::new(""))); }

/// A relative link target is resolved against the directory holding the link.
#[cfg(unix)]
#[test]
fn a_relative_link_target_is_resolved() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let target = directory.path().join("actual.json");
    fs::write(&target, b"{}")?;
    let link = directory.path().join("alias.json");
    std::os::unix::fs::symlink("actual.json", &link)?;

    assert_eq!(
        canonical_path(&link)?,
        fs::canonicalize(&target)?,
        "a relative link must resolve to the target beside it"
    );
    Ok(())
}

/// An absolute link target outside the linking directory is resolved.
///
/// This is the case `cap_std::fs::Dir::canonicalize` refuses, and why the
/// helper resolves components itself.
#[cfg(unix)]
#[test]
fn an_absolute_link_target_outside_the_directory_is_resolved() -> io::Result<()> {
    let outside = tempfile::tempdir()?;
    let target = outside.path().join("actual.json");
    fs::write(&target, b"{}")?;
    let inside = tempfile::tempdir()?;
    let link = inside.path().join("alias.json");
    std::os::unix::fs::symlink(&target, &link)?;

    assert_eq!(
        canonical_path(&link)?,
        fs::canonicalize(&target)?,
        "an absolute target must resolve even though it leaves the link's directory"
    );
    Ok(())
}

/// A chain within the traversal bound resolves.
#[cfg(unix)]
#[test]
fn a_chain_shorter_than_the_bound_resolves() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    // Resolve the temporary root first: a host whose temporary directory sits
    // below a symbolic link would otherwise count that ancestor against the
    // chain's own traversals, and the control would fail for a reason it does
    // not test. The alias cases above cover linked ancestors.
    let root = fs::canonicalize(directory.path())?;
    let target = root.join("target");
    fs::write(&target, b"x")?;
    let mut previous = target.clone();
    for index in 0..(MAX_SYMLINK_TRAVERSALS - 1) {
        let link = root.join(format!("link{index}"));
        std::os::unix::fs::symlink(&previous, &link)?;
        previous = link;
    }

    assert_eq!(
        canonical_path(&previous)?,
        fs::canonicalize(&target)?,
        "a link chain below the bound must resolve to its final target"
    );
    Ok(())
}

/// A link loop terminates with the loop error rather than resolving for ever.
#[cfg(unix)]
#[test]
fn a_link_loop_is_reported_rather_than_followed() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let link = directory.path().join("loop");
    std::os::unix::fs::symlink(&link, &link)?;
    let error = canonical_path(&link).expect_err("a self-referential link cannot canonicalize");

    // `FilesystemLoop` is still unstable on the pinned toolchain, so the
    // message carries the diagnosis and the kind stays `Other`.
    assert_eq!(
        error.kind(),
        io::ErrorKind::Other,
        "a cycle must be reported as a fault, not as an absence: {error}"
    );
    assert!(
        error
            .to_string()
            .contains("too many levels of symbolic links"),
        "the error must name the loop: {error}"
    );
    Ok(())
}

/// A trailing separator still requires the final component to be a directory.
///
/// `Path::components` normalizes the separator away, so without recording the
/// requirement first, `file/` and a link whose target is `file/` would resolve
/// to a file where the operating system reports `NotADirectory`.
#[cfg(unix)]
#[test]
fn a_trailing_separator_requires_a_directory() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let file = directory.path().join("actual.json");
    fs::write(&file, b"{}")?;
    let spelled_as_directory = PathBuf::from(format!("{}/", file.display()));
    let error = canonical_path(&spelled_as_directory)
        .expect_err("a file spelled with a trailing separator is not a directory");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "a trailing separator must keep requiring a directory: {error}"
    );

    let link = directory.path().join("alias.json");
    std::os::unix::fs::symlink(format!("{}/", file.display()), &link)?;
    let error = canonical_path(&link)
        .expect_err("a link whose target ends in a separator requires a directory");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "a link target's trailing separator must keep requiring a directory: {error}"
    );

    let spelled_with_dot = PathBuf::from(format!("{}/.", file.display()));
    let error = canonical_path(&spelled_with_dot)
        .expect_err("a file spelled with a final `.` is not a directory");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "a final `.` component must keep requiring a directory: {error}"
    );

    let link_with_dot = directory.path().join("alias-dot.json");
    std::os::unix::fs::symlink(format!("{}/.", file.display()), &link_with_dot)?;
    let error = canonical_path(&link_with_dot)
        .expect_err("a link whose target ends in `/.` requires a directory");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "a link target's final `.` must keep requiring a directory: {error}"
    );

    let spelled_parent = PathBuf::from(format!("{}/..", file.display()));
    let error =
        canonical_path(&spelled_parent).expect_err("a file cannot be traversed to its parent");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "a `..` after a file must refuse it rather than pop lexically: {error}"
    );

    let nested = directory.path().join("nested");
    fs::create_dir(&nested)?;
    for spelling in [
        format!("{}/", nested.display()),
        format!("{}/.", nested.display()),
    ] {
        assert_eq!(
            canonical_path(Path::new(&spelling))?,
            canonical_path(&nested)?,
            "a directory spelled with `{spelling}` must still resolve"
        );
    }
    Ok(())
}

/// Opening a parent yields the containing directory and the final name.
#[test]
fn an_open_parent_reports_the_directory_and_name() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let stamp = directory.path().join("stamp");
    fs::write(&stamp, b"contents")?;
    let (capability, name) = open_parent(&stamp)?;

    assert_eq!(
        name, "stamp",
        "the final component must be returned separately from its directory"
    );
    assert_eq!(
        capability.read_to_string(&name)?,
        "contents",
        "the capability must be rooted at the directory holding the entry"
    );
    Ok(())
}

/// A missing parent is reported as absence, not opened as some other root.
#[test]
fn a_missing_parent_is_not_found() {
    let directory = tempfile::tempdir().expect("temp dir");
    assert_absent(|| open_parent(&directory.path().join("absent/stamp")));
}

/// A regular file is not a directory capability.
#[test]
fn a_file_is_not_a_directory() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let file = directory.path().join("file");
    fs::write(&file, b"x")?;
    let error = open_dir(&file).expect_err("a regular file must not open as a directory");

    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "the artefact check names this state as `not a directory`: {error}"
    );
    Ok(())
}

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

/// A filesystem root is metadata of a directory, as `Path::is_dir` reported.
#[cfg(unix)]
#[test]
fn a_filesystem_root_has_directory_metadata() -> io::Result<()> {
    let root = metadata(Path::new("/"))?;

    assert!(
        root.is_dir(),
        "the filesystem root must answer as a directory: {root:?}"
    );
    Ok(())
}

/// Reading an outward link follows it, as `std::fs::read_to_string` did.
#[cfg(unix)]
#[test]
fn read_to_string_follows_an_outward_link() -> io::Result<()> {
    let outside = tempfile::tempdir()?;
    let target = outside.path().join("shared");
    fs::write(&target, b"contents")?;
    let inside = tempfile::tempdir()?;
    let link = inside.path().join("stamp");
    std::os::unix::fs::symlink(&target, &link)?;

    assert_eq!(
        read_to_string(&link)?,
        "contents",
        "a link to another directory must still be readable through the boundary"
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

/// Opening a directory link follows it, as every caller's path does.
#[cfg(unix)]
#[test]
fn an_open_directory_link_follows_its_target() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let target = directory.path().join("target");
    fs::create_dir_all(&target)?;
    fs::write(target.join("entry"), b"x")?;
    let link = directory.path().join("link");
    std::os::unix::fs::symlink(&target, &link)?;

    let capability = open_dir(&link)?;

    assert_eq!(
        capability.read_to_string("entry")?,
        "x",
        "the capability must be rooted at the link's target"
    );
    Ok(())
}
