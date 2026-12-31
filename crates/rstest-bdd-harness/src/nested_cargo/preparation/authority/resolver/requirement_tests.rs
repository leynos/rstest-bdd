//! Checks that the directory requirement follows the whole resolved chain and
//! that a chain past the traversal bound is reported as the operating
//! system's loop.
//!
//! `canonical_path_requiring_directory` reports whether the spelling the
//! resolver walked asked for a directory. A final link whose target ends in a
//! separator sets that requirement while the chain is followed, so the answer
//! must be read after resolution rather than from the first spelling alone.

use std::{
    fs,
    io,
    path::{Path, PathBuf},
};

use super::{
    super::{MAX_CANONICALIZE_TRAVERSALS, MAX_SYMLINK_TRAVERSALS, lookup_path},
    canonical_path,
    canonical_path_requiring_directory,
};

/// Build a link chain of `further` links, returned innermost first.
///
/// `root` must already be canonical so its own path holds no link. The last
/// link points at the regular file `target`; each earlier link points at the
/// one after it. The returned vector ends with the link a caller names.
fn link_chain(root: &Path, target: &Path, further: usize) -> io::Result<Vec<PathBuf>> {
    let mut links = Vec::with_capacity(further);
    let mut previous = target.to_path_buf();
    for index in 0..further {
        let link = root.join(format!("link{index}"));
        std::os::unix::fs::symlink(&previous, &link)?;
        links.push(link.clone());
        previous = link;
    }
    Ok(links)
}

/// A chain of exactly the `canonicalize` bound resolves, and one link more is
/// a loop, as `std::fs::canonicalize` reports it.
///
/// `std::fs::canonicalize` follows `MAX_CANONICALIZE_TRAVERSALS` links in one
/// path (Linux 40, and 33 on macOS where `realpath` permits one more than the
/// kernel lookup) and reports `ELOOP` at the next one. The resolver's
/// canonicalizing entry point uses the same bound, so the two agree on both
/// sides of the boundary.
#[test]
fn a_chain_past_the_bound_reports_the_operating_system_loop() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let within = root.join("within");
    fs::create_dir(&within)?;
    let within_target = within.join("target");
    fs::write(&within_target, b"x")?;
    let within_links = link_chain(&within, &within_target, MAX_CANONICALIZE_TRAVERSALS)?;
    let within_outer = within_links.last().expect("the chain is not empty");

    assert_eq!(
        canonical_path(within_outer)?,
        within_target,
        "a chain of exactly the canonicalize bound must resolve to its final target"
    );
    assert_eq!(
        canonical_path(within_outer)?,
        fs::canonicalize(within_outer)?,
        "the within-bound chain must agree with std::fs::canonicalize"
    );

    let beyond = root.join("beyond");
    fs::create_dir(&beyond)?;
    let beyond_target = beyond.join("target");
    fs::write(&beyond_target, b"x")?;
    let beyond_links = link_chain(&beyond, &beyond_target, MAX_CANONICALIZE_TRAVERSALS + 1)?;
    let beyond_outer = beyond_links.last().expect("the chain is not empty");
    let baseline = fs::canonicalize(beyond_outer)
        .expect_err("the operating system reports one link past the bound as a loop");
    let error = canonical_path(beyond_outer)
        .expect_err("the resolver must refuse one link past the bound as a loop");

    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a chain past the bound must keep the operating system's loop code: {error}"
    );
    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a chain past the bound must be classified as a loop: {error}"
    );
    assert_eq!(
        error.to_string(),
        baseline.to_string(),
        "a chain past the bound must carry the baseline's loop message: {error}"
    );
    Ok(())
}

/// A chain of exactly the lookup bound resolves, and one link more is a loop,
/// as `std::fs::metadata` reports it.
///
/// The input hash and the stamp read resolve paths the baseline looked up
/// directly, so their bound is the kernel lookup's `MAX_SYMLINK_TRAVERSALS`
/// (Linux 40, macOS 32) rather than `realpath`'s. This pins both sides of that
/// boundary against `std::fs::metadata`, including the one-link difference on a
/// platform where the two bounds differ.
#[test]
fn a_lookup_chain_past_the_bound_reports_the_operating_system_loop() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let within = root.join("within");
    fs::create_dir(&within)?;
    let within_target = within.join("target");
    fs::write(&within_target, b"x")?;
    let within_links = link_chain(&within, &within_target, MAX_SYMLINK_TRAVERSALS)?;
    let within_outer = within_links.last().expect("the chain is not empty");

    assert_eq!(
        lookup_path(within_outer)?,
        within_target,
        "a chain of exactly the lookup bound must resolve to its final target"
    );
    fs::metadata(within_outer).expect("std::fs::metadata resolves the lookup-bound chain");
    assert_eq!(
        lookup_path(within_outer)?,
        fs::canonicalize(within_outer)?,
        "the lookup-bound chain must resolve to the baseline's canonical spelling"
    );

    let beyond = root.join("beyond");
    fs::create_dir(&beyond)?;
    let beyond_target = beyond.join("target");
    fs::write(&beyond_target, b"x")?;
    let beyond_links = link_chain(&beyond, &beyond_target, MAX_SYMLINK_TRAVERSALS + 1)?;
    let beyond_outer = beyond_links.last().expect("the chain is not empty");
    let baseline = fs::metadata(beyond_outer)
        .expect_err("std::fs::metadata reports one link past the lookup bound as a loop");
    let error = lookup_path(beyond_outer)
        .expect_err("the resolver must refuse one link past the lookup bound as a loop");

    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a lookup chain past the bound must keep the operating system's loop code: {error}"
    );
    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a lookup chain past the bound must be classified as a loop: {error}"
    );
    Ok(())
}

/// A trailing separator on the final link target reaches the caller.
///
/// The path itself has no separator of its own, so only a requirement
/// recorded while following the link can answer `true`.
#[test]
fn a_trailing_separator_on_a_final_link_target_is_reported() -> std::io::Result<()> {
    let directory = tempfile::tempdir()?;
    let stamp = directory.path().join("stamp");
    fs::create_dir(&stamp)?;
    let link = directory.path().join("alias");
    std::os::unix::fs::symlink(format!("{}/", stamp.display()), &link)?;

    let mut traversals = 0;
    let (resolved, requires_directory) =
        canonical_path_requiring_directory(&link, &mut traversals)?;

    assert!(
        requires_directory,
        "a link whose target ends in a separator must report the requirement: {}",
        resolved.display()
    );
    assert_eq!(
        traversals, 1,
        "the check must follow exactly the one link the path names"
    );
    Ok(())
}
