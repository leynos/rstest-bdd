//! Checks that link-target directory opens cannot follow an unclassified link.
//!
//! The relative-target walk classifies each component with `symlink_metadata`
//! and then opens it with a no-follow open. A link that replaces a component
//! between those steps must be discovered by the refused open and followed
//! through the walk's own count, rather than followed by the kernel for free.
//! The hook substitutes the component immediately before the open.

use std::{fs, io, io::Read as _, os::unix::fs::symlink, path::Path};

use cap_std::{ambient_authority, fs::Dir};

use super::{
    super::authority::{MAX_SYMLINK_TRAVERSALS, loop_error},
    walk::resolve_testing,
};

/// Resolve `target` relative to `root` with a hook that replaces `original`
/// with a link to `replacement`.
fn resolve_with_replacement(
    root: &Path,
    target: &str,
    hook: Box<dyn FnMut() -> io::Result<()>>,
) -> io::Result<(super::Target, usize)> {
    let directory = Dir::open_ambient_dir(root, ambient_authority())?;
    let mut traversals = 0;
    let resolved = resolve_testing(directory, Path::new(target), &mut traversals, hook)?;
    Ok((resolved, traversals))
}

/// Install the hook that renames `original` away and links `replacement`.
fn replace_hook(
    original: &Path,
    moved: &Path,
    replacement: &str,
) -> Box<dyn FnMut() -> io::Result<()>> {
    let original = original.to_path_buf();
    let moved = moved.to_path_buf();
    let replacement = replacement.to_owned();
    Box::new(move || {
        fs::rename(&original, &moved)?;
        symlink(&replacement, &original)?;
        Ok(())
    })
}

/// An intermediate component replaced by a link in the open window is
/// followed and counted.
#[test]
fn an_intermediate_component_replaced_by_a_link_is_followed_and_counted() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    fs::write(original.join("entry"), b"original")?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    fs::write(target.join("entry"), b"replacement")?;
    let moved = root.join("moved");

    let (resolved, traversals) = resolve_with_replacement(
        &root,
        "component/entry",
        replace_hook(&original, &moved, "target"),
    )?;

    assert_eq!(
        traversals, 1,
        "the replacement link must be charged to the walk's budget"
    );
    match resolved {
        super::Target::Entry { parent, name, .. } => {
            let mut contents = String::new();
            let mut file = parent.open(&name)?;
            file.read_to_string(&mut contents)?;
            assert_eq!(
                contents, "replacement",
                "the walk must continue into the replacement tree's entry"
            );
        }
        super::Target::Directory(_) => {
            panic!("the intermediate replacement must end at the named entry")
        }
    }
    Ok(())
}

/// A final directory replaced by a link in the open window is followed and
/// counted.
#[test]
fn a_final_directory_replaced_by_a_link_is_followed_and_counted() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    fs::write(target.join("data"), b"replacement")?;
    let moved = root.join("moved");

    let (resolved, traversals) = resolve_with_replacement(
        &root,
        "component",
        replace_hook(&original, &moved, "target"),
    )?;

    assert_eq!(
        traversals, 1,
        "the replacement link at the final component must be charged"
    );
    match resolved {
        super::Target::Directory(directory) => {
            assert_eq!(
                directory.read_to_string("data")?,
                "replacement",
                "the walk must return the replacement directory's capability"
            );
        }
        super::Target::Entry { .. } => {
            panic!("an opened directory target must resolve to a directory capability")
        }
    }
    Ok(())
}

/// A replacement link past the walk's budget is reported as the loop.
#[test]
fn a_replacement_link_past_the_budget_is_refused() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    let moved = root.join("moved");

    let directory = Dir::open_ambient_dir(&root, ambient_authority())?;
    let mut traversals = MAX_SYMLINK_TRAVERSALS;
    let outcome = resolve_testing(
        directory,
        Path::new("component"),
        &mut traversals,
        replace_hook(&original, &moved, "target"),
    );

    let Err(error) = outcome else {
        panic!("a replacement link past the walk's budget must be refused");
    };
    assert_eq!(
        error.raw_os_error(),
        loop_error().raw_os_error(),
        "the refusal must be the operating system's loop error: {error}"
    );
    Ok(())
}

/// An absolute final replacement link is re-anchored at its own target.
///
/// The refused open discovers the final directory was replaced by a link.
/// Reading the link's text and resolving it from the current directory would
/// drop the root marker and look for a relative `tmp/...` below the listing.
/// The walk must re-anchor at the absolute target's volume root, charge the
/// link, and return the target directory.
#[test]
fn an_absolute_final_replacement_link_is_re_anchored() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    fs::write(target.join("data"), b"replacement")?;
    let moved = root.join("moved");

    let (resolved, traversals) = resolve_with_replacement(
        &root,
        "component",
        replace_hook(
            &original,
            &moved,
            target.to_str().expect("target path is UTF-8"),
        ),
    )?;

    assert_eq!(
        traversals, 1,
        "the absolute replacement link must be charged to the walk's budget"
    );
    match resolved {
        super::Target::Directory(directory) => {
            assert_eq!(
                directory.read_to_string("data")?,
                "replacement",
                "the walk must re-anchor at the absolute link's target"
            );
        }
        super::Target::Entry { .. } => {
            panic!("an opened directory target must resolve to a directory capability")
        }
    }
    Ok(())
}
