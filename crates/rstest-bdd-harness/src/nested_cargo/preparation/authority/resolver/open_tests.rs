//! Checks that a directory open cannot follow an unclassified link.
//!
//! The resolver opens each directory component without following links, so a
//! link that replaces a directory after the walk classified it must be
//! discovered by the refused open and followed through the walk's own
//! counter. The hook substitutes the component immediately before the open,
//! which is the window a classification-then-open sequence exposes.

use std::{
    ffi::{OsStr, OsString},
    fs,
    io,
    os::unix::fs::symlink,
    path::Path,
};

use super::{super::MAX_SYMLINK_TRAVERSALS, Resolver, loop_error};

/// Build a resolver whose next component is `name` below `root`.
///
/// The resolver is built with the final-directory requirement the input walk
/// applies and is positioned as if `name` had already been classified as a
/// directory, leaving the open of that component to the test.
fn resolver_before<'a>(
    root: &Path,
    name: &str,
    traversals: &'a mut usize,
) -> io::Result<Resolver<'a>> {
    let mut resolver = Resolver::for_lookup(&root.join(name), traversals)?.require_directory();
    // The pending list is stored reversed, so the walk pops the volume's
    // ancestor components first; walk them the way the resolver would.
    while resolver.pending.last().is_some_and(|next| next != name) {
        let Some(ancestor) = resolver.pending.pop() else {
            unreachable!("the loop condition found an ancestor");
        };
        resolver.step(&ancestor)?;
    }
    let next = resolver.pending.pop();
    assert_eq!(
        next,
        Some(OsString::from(name)),
        "the walk must next visit the component the test replaces"
    );
    Ok(resolver)
}

/// Install the hook that replaces `original` with a link to `replacement`.
///
/// `replacement` may be relative to the link's directory or an absolute path;
/// the resolver follows either form, re-anchoring at the target's volume root
/// for an absolute one.
fn replace_with_link(
    resolver: &mut Resolver<'_>,
    original: &Path,
    moved: &Path,
    replacement: &Path,
) {
    let original = original.to_path_buf();
    let moved = moved.to_path_buf();
    let replacement = replacement.to_path_buf();
    resolver.before_open = Some(Box::new(move || {
        fs::rename(&original, &moved)?;
        symlink(&replacement, &original)?;
        Ok(())
    }));
}

/// Replace a directory with a link in the open window and check the count.
///
/// The walk classified `component` as a directory and then the hook replaced
/// it with a link to `target`. The open refuses the link, so the walk follows
/// it itself: the link is charged to the traversal count and the resolved
/// spelling is the link's target, not the replaceable spelling.
#[test]
fn a_link_replacing_a_classified_directory_is_followed_and_counted() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    fs::write(original.join("entry"), b"original")?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    fs::write(target.join("entry"), b"replacement")?;
    let moved = root.join("moved");

    let mut traversals = 0;
    let mut resolver = resolver_before(&root, "component", &mut traversals)?;
    replace_with_link(&mut resolver, &original, &moved, Path::new("target"));

    resolver.descend(OsStr::new("component"))?;
    while let Some(component) = resolver.pending.pop() {
        resolver.step(&component)?;
    }
    let reached = resolver.resolved.clone();
    let entry = resolver.directory.read_to_string("entry")?;
    drop(resolver);

    assert_eq!(
        traversals, 1,
        "the replacement link must be charged to the walk's budget"
    );
    assert_eq!(
        reached, target,
        "the walk must resolve to the link's target spelling"
    );
    assert_eq!(
        entry, "replacement",
        "the capability must reach the tree the link names"
    );
    Ok(())
}

/// A replacement link that spends past the budget is reported as the loop.
///
/// The walk has already used its whole budget before the component is opened.
/// Following the replacement link must increment the count and refuse the
/// walk, rather than letting the open follow it for free.
#[test]
fn a_replacement_link_past_the_budget_is_refused() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    let moved = root.join("moved");

    let mut traversals = MAX_SYMLINK_TRAVERSALS;
    let mut resolver = resolver_before(&root, "component", &mut traversals)?;
    replace_with_link(&mut resolver, &original, &moved, Path::new("target"));

    let error = resolver
        .descend(OsStr::new("component"))
        .expect_err("a replacement link past the walk's budget must be refused");

    assert_eq!(
        error.raw_os_error(),
        loop_error().raw_os_error(),
        "the refusal must be the operating system's loop error: {error}"
    );
    Ok(())
}

/// An absolute replacement link is followed and counted like a relative one.
///
/// The open refuses the link substituted in the open window; the resolver
/// then reads the link and re-anchors at the absolute target's volume root,
/// charging the link and continuing from that root. The resolved spelling is
/// the absolute target, a different tree from the original directory.
#[test]
fn an_absolute_link_replacing_a_classified_directory_is_followed_and_counted() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    fs::write(original.join("entry"), b"original")?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    fs::write(target.join("entry"), b"replacement")?;
    let moved = root.join("moved");

    let mut traversals = 0;
    let mut resolver = resolver_before(&root, "component", &mut traversals)?;
    replace_with_link(&mut resolver, &original, &moved, &target);

    resolver.descend(OsStr::new("component"))?;
    while let Some(component) = resolver.pending.pop() {
        resolver.step(&component)?;
    }
    let reached = resolver.resolved.clone();
    let entry = resolver.directory.read_to_string("entry")?;
    drop(resolver);

    assert_eq!(
        traversals, 1,
        "the absolute replacement link must be charged to the walk's budget"
    );
    assert_eq!(
        reached, target,
        "the walk must re-anchor at the absolute link target's spelling"
    );
    assert_eq!(
        entry, "replacement",
        "the capability must reach the absolute target tree"
    );
    Ok(())
}
