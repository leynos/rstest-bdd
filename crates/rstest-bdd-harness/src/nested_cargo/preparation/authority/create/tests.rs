//! Creation cases for [`create_dir_all`](super::create_dir_all).
//!
//! The boundary creates the stamp's directory before writing into it. These
//! cases pin that creation walks the path's components in order beneath the
//! volume capability: an existing chain is extended, a missing component
//! before `..` is created first, a file in the way keeps the operating
//! system's refusal, and the link-traversal bound matches the baseline across
//! components.

#[cfg(unix)]
use std::ffi::OsStr;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
use std::{fs, io};

#[cfg(unix)]
use super::super::open_dir;
#[cfg(unix)]
use super::Creation;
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

/// A relative link is followed from the handle that holds the directory.
///
/// After the directory is renamed and replaced, the held capability still
/// names the listed tree. Following its link from that handle must enter the
/// listed target; reopening the logical path would enter the replacement.
#[cfg(unix)]
#[test]
fn creation_follows_a_relative_link_from_the_opened_directory() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let original = root.path().join("original");
    let target = original.join("target");
    fs::create_dir_all(&target)?;
    fs::write(target.join("marker"), b"original")?;
    std::os::unix::fs::symlink("target", original.join("link"))?;
    let directory = open_dir(&original)?;

    let moved = root.path().join("moved");
    fs::rename(&original, &moved)?;
    let replacement = root.path().join("replacement");
    fs::create_dir_all(&replacement)?;
    fs::write(replacement.join("marker"), b"replacement")?;
    fs::create_dir_all(&original)?;
    std::os::unix::fs::symlink(&replacement, original.join("link"))?;

    let mut creation = Creation {
        directory,
        traversals: 0,
        has_remainder: false,
    };
    creation.step(OsStr::new("link"))?;

    assert_eq!(
        creation.directory.read_to_string("marker")?,
        "original",
        "the link must resolve from the handle that listed it"
    );
    Ok(())
}

/// A parent step ascends from the handle the walk holds.
///
/// Renaming and replacing the logical parent after the child was opened must
/// not redirect `..` to the replacement tree.
#[cfg(unix)]
#[test]
fn creation_ascends_from_the_opened_directory() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let original_parent = root.path().join("parent");
    let child = original_parent.join("child");
    fs::create_dir_all(&child)?;
    fs::write(original_parent.join("marker"), b"original")?;
    let directory = open_dir(&child)?;

    let moved_parent = root.path().join("moved-parent");
    fs::rename(&original_parent, &moved_parent)?;
    let replacement_parent = root.path().join("parent");
    fs::create_dir_all(replacement_parent.join("child"))?;
    fs::write(replacement_parent.join("marker"), b"replacement")?;

    let mut creation = Creation {
        directory,
        traversals: 0,
        has_remainder: false,
    };
    creation.step(OsStr::new(".."))?;

    assert_eq!(
        creation.directory.read_to_string("marker")?,
        "original",
        "a parent step must ascend from the held handle rather than the logical path"
    );
    Ok(())
}

/// Build the path of `links` `link` components under `root`, then `stamp`.
#[cfg(target_os = "linux")]
fn link_chain_path(root: &Path, links: usize) -> PathBuf {
    let mut path = root.to_path_buf();
    for _ in 0..links {
        path.push("link");
    }
    path.push("stamp");
    path
}

/// One chain of `link` components to compare against `std::fs`.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct LinkChain {
    name: &'static str,
    links: usize,
    /// Each `link` component is three hops (`link -> hop -> inner -> .`)
    /// rather than one (`link -> .`).
    nested: bool,
    should_succeed: bool,
}

/// Prepare a root whose `link` component is one or three symbolic links.
#[cfg(target_os = "linux")]
fn prepare_links(root: &Path, nested: bool) -> io::Result<()> {
    fs::create_dir_all(root)?;
    if nested {
        std::os::unix::fs::symlink("hop", root.join("link"))?;
        std::os::unix::fs::symlink("inner", root.join("hop"))?;
        std::os::unix::fs::symlink(".", root.join("inner"))?;
    } else {
        std::os::unix::fs::symlink(".", root.join("link"))?;
    }
    Ok(())
}

/// Compare one capability creation outcome with the `std::fs` baseline.
#[cfg(target_os = "linux")]
fn assert_creation_matches_baseline(root: &Path, chain: LinkChain) -> io::Result<()> {
    let LinkChain {
        name,
        links,
        nested,
        should_succeed,
    } = chain;
    let baseline_root = root.join(format!("{name}-baseline"));
    let capability_root = root.join(format!("{name}-capability"));
    prepare_links(&baseline_root, nested)?;
    prepare_links(&capability_root, nested)?;
    let baseline = fs::create_dir_all(link_chain_path(&baseline_root, links));
    let capability = create_dir_all(&link_chain_path(&capability_root, links));

    assert_eq!(
        baseline.is_ok(),
        should_succeed,
        "{name}: the baseline must be the control: {baseline:?}"
    );
    assert_eq!(
        capability.is_ok(),
        baseline.is_ok(),
        "{name}: capability creation must match the baseline outcome: {capability:?}"
    );
    if should_succeed {
        assert!(
            capability_root.join("stamp").is_dir(),
            "{name}: the capability walk must create the final directory"
        );
        assert!(
            baseline_root.join("stamp").is_dir(),
            "{name}: the baseline must create the final directory"
        );
    } else {
        let baseline_error = baseline.expect_err("the baseline must refuse creation");
        let error = capability.expect_err("over the bound must refuse creation");
        assert_eq!(
            error.raw_os_error(),
            baseline_error.raw_os_error(),
            "{name}: the refusal must preserve the operating system's loop code: {error}"
        );
        assert_eq!(
            error.kind(),
            baseline_error.kind(),
            "{name}: the refusal must keep the baseline's classification: {error}"
        );
        assert_eq!(
            error.to_string(),
            baseline_error.to_string(),
            "{name}: the refusal must carry the baseline's loop message: {error}"
        );
    }
    Ok(())
}

/// Component-wise creation carries the operating system's traversal bound.
///
/// `std::fs::create_dir_all` hands the whole path to the operating system,
/// which counts every symbolic link in it against one bound. The capability
/// walk resolves one component at a time, so it must carry the count across
/// components and into each link's target; otherwise a path of 41 `link -> .`
/// components, or 14 three-hop links, would create the directory where the
/// baseline reports `ELOOP`.
#[cfg(target_os = "linux")]
#[test]
fn creation_preserves_the_baseline_link_traversal_limit() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    // Canonicalize the root so no symbolic link in the host's temporary path
    // counts against either side of the comparison.
    let root = fs::canonicalize(directory.path())?;
    assert_creation_matches_baseline(
        &root,
        LinkChain {
            name: "below-bound",
            links: 40,
            nested: false,
            should_succeed: true,
        },
    )?;
    assert_creation_matches_baseline(
        &root,
        LinkChain {
            name: "at-bound",
            links: 41,
            nested: false,
            should_succeed: false,
        },
    )?;
    assert_creation_matches_baseline(
        &root,
        LinkChain {
            name: "nested-below-bound",
            links: 13,
            nested: true,
            should_succeed: true,
        },
    )?;
    assert_creation_matches_baseline(
        &root,
        LinkChain {
            name: "nested-at-bound",
            links: 14,
            nested: true,
            should_succeed: false,
        },
    )?;
    Ok(())
}
