//! Checks that the resolver returns the containing capability it counted the
//! path's links for, rather than a spelling reopened by name.
//!
//! The input walk binds the parent's link count to the capability the entry is
//! read through, so the count and the opened tree must come from one
//! resolution. These cases replace the resolved parent's spelling after the
//! count is taken and check the capability still reaches the original tree.

use std::{fs, io, os::unix::fs::symlink};

use super::super::authority::{MAX_SYMLINK_TRAVERSALS, resolve_parent_counting};

/// The containing capability is the one the resolver counted links for.
///
/// Resolving the parent and then opening its canonical spelling by name would
/// leave the counted path replaceable. The capability returned by the
/// resolution must reach the tree the count describes: after the parent is
/// renamed and a replacement is left at its old spelling, reading through the
/// capability still finds the original entry.
#[test]
fn a_resolved_parent_capability_keeps_the_tree_its_count_describes() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("original");
    let moved = root.join("moved");
    let elsewhere = root.join("elsewhere");
    fs::create_dir(&original)?;
    fs::create_dir(&elsewhere)?;
    fs::write(original.join("entry"), b"original")?;
    fs::write(elsewhere.join("entry"), b"replacement")?;

    let mut traversals = 0;
    let parent = resolve_parent_counting(&original.join("entry"), &mut traversals)?;
    assert_eq!(
        traversals, 0,
        "a parent with no links must count no traversals"
    );
    fs::rename(&original, &moved)?;
    symlink("elsewhere", &original)?;
    assert_eq!(
        fs::read_to_string(original.join("entry"))?,
        "replacement",
        "reopening the spelling after the replacement must reach the new tree"
    );

    assert_eq!(
        parent.directory.read_to_string(&parent.name)?,
        "original",
        "the capability must reach the tree the count describes, not the replacement"
    );
    Ok(())
}

/// A replacement parent holding a link chain cannot separate the count from the
/// opened tree.
///
/// On Linux a zero-link parent can be replaced by a chain of links before the
/// entry is read. The returned capability must still be the original
/// directory, so the entry link is classified and hashed from the tree the
/// count described rather than from a directory reached through the chain.
#[test]
fn a_replaced_parent_spelling_does_not_reach_through_the_capability() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("original");
    let moved = root.join("moved");
    let chain_root = root.join("chain_root");
    fs::create_dir(&original)?;
    fs::create_dir(&chain_root)?;
    fs::write(original.join("entry"), b"original")?;
    let target_dir = chain_root.join("target");
    fs::create_dir(&target_dir)?;
    fs::write(target_dir.join("entry"), b"replacement")?;
    let mut previous = target_dir.clone();
    for index in 0..(MAX_SYMLINK_TRAVERSALS - 1) {
        let link = chain_root.join(format!("link{index}"));
        symlink(&previous, &link)?;
        previous = link;
    }

    let mut traversals = 0;
    let parent = resolve_parent_counting(&original.join("entry"), &mut traversals)?;
    fs::rename(&original, &moved)?;
    symlink(&previous, &original)?;
    assert_eq!(
        fs::read_to_string(original.join("entry"))?,
        "replacement",
        "reopening the spelling must follow the replacement chain to its target"
    );

    assert_eq!(
        parent.directory.read_to_string(&parent.name)?,
        "original",
        "the capability must not follow the replacement chain to its target"
    );
    Ok(())
}
