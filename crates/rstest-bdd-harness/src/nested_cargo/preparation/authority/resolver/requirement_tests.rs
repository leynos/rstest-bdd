//! Checks that the directory requirement follows the whole resolved chain.
//!
//! `canonical_path_requiring_directory` reports whether the spelling the
//! resolver walked asked for a directory. A final link whose target ends in a
//! separator sets that requirement while the chain is followed, so the answer
//! must be read after resolution rather than from the first spelling alone.

use std::fs;

use super::canonical_path_requiring_directory;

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
