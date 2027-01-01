//! Checks that a missing component replaced by a link during creation is
//! followed as a link and charged to the shared traversal count.
//!
//! The creation walk classifies a component with `symlink_metadata`, then
//! opens or creates it. A link installed after that classification, or one
//! that wins the creation race, must not be followed by a plain open. The
//! hooks exercise the open window and the creation window deterministically at
//! the creation boundary.

use std::{ffi::OsStr, fs, io, os::unix::fs::symlink};

use cap_std::fs::Dir;

use super::{Creation, MAX_SYMLINK_TRAVERSALS, loop_error};

/// Start a creation walk at `directory` with an open hook installed.
fn creation_with_open_hook(directory: Dir, hook: Box<dyn FnMut() -> io::Result<()>>) -> Creation {
    let mut creation = Creation::starting(directory);
    creation.before_open = Some(hook);
    creation
}

/// Start a creation walk at `directory` with a creation hook installed.
fn creation_with_create_hook(directory: Dir, hook: Box<dyn FnMut() -> io::Result<()>>) -> Creation {
    let mut creation = Creation::starting(directory);
    creation.before_create = Some(hook);
    creation
}

/// Install a hook that links `component` to `target` before it is opened.
fn link_hook(component: &std::path::Path, target: &str) -> Box<dyn FnMut() -> io::Result<()>> {
    let component = component.to_path_buf();
    let target = target.to_owned();
    Box::new(move || symlink(&target, &component))
}

/// A link installed before the missing component's no-follow open is followed
/// and counted.
#[test]
fn a_link_installed_before_the_open_is_followed_and_counted() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let target = root.path().join("target");
    fs::create_dir(&target)?;
    let directory = super::open_dir(root.path())?;
    let component = root.path().join("stamp");
    let mut creation = creation_with_open_hook(directory, link_hook(&component, "target"));

    creation.has_remainder = false;
    creation.step(OsStr::new("stamp"))?;

    assert_eq!(
        creation.traversals, 1,
        "the installed link must be charged to the shared traversal count"
    );
    creation.directory.write("probe", b"written")?;

    assert_eq!(
        fs::read(target.join("probe"))?,
        b"written",
        "the creation walk must continue in the link's target"
    );
    Ok(())
}

/// A link installed before creation is discovered by the reopen and counted.
#[test]
fn a_link_installed_before_creation_is_followed_and_counted() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let target = root.path().join("target");
    fs::create_dir(&target)?;
    let directory = super::open_dir(root.path())?;
    let component = root.path().join("stamp");
    let mut creation = creation_with_create_hook(directory, link_hook(&component, "target"));

    creation.has_remainder = false;
    creation.step(OsStr::new("stamp"))?;

    creation.directory.write("probe", b"written")?;

    assert_eq!(
        creation.traversals, 1,
        "the winning link must be charged to the shared traversal count"
    );
    assert_eq!(
        fs::read(target.join("probe"))?,
        b"written",
        "the creation walk must continue in the link's target"
    );
    Ok(())
}

/// A link installed in either window past the budget reports the loop.
#[test]
fn a_replacement_link_past_the_budget_is_refused() -> io::Result<()> {
    for install_before_create in [false, true] {
        let root = tempfile::tempdir()?;
        let target = root.path().join("target");
        fs::create_dir(&target)?;
        let directory = super::open_dir(root.path())?;
        let component = root.path().join("stamp");
        let hook = link_hook(&component, "target");
        let mut creation = if install_before_create {
            creation_with_create_hook(directory, hook)
        } else {
            creation_with_open_hook(directory, hook)
        };
        creation.traversals = MAX_SYMLINK_TRAVERSALS;
        // An intermediate component keeps the baseline's lookup-loop refusal;
        // a final link is the `mkdir` `AlreadyExists` case instead.
        creation.has_remainder = true;

        let outcome = creation.step(OsStr::new("stamp"));

        let Err(error) = outcome else {
            panic!("a replacement link past the budget must be refused");
        };
        assert_eq!(
            error.raw_os_error(),
            loop_error().raw_os_error(),
            "the refusal must be the operating system's loop error: {error}"
        );
    }
    Ok(())
}
