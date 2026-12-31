//! Regression cases for links resolved through an open directory capability.
//!
//! The walk reads a symbolic link through the capability that listed it. These
//! cases pin that its target is resolved from that same handle: a directory
//! renamed after its handle is opened, and a replacement left at its old path,
//! must not change the digest of the tree the handle still reaches. They also
//! cover the relative-target forms the capability-bound resolver handles —
//! climbing above the listed directory, chains, cycles, dangling targets and a
//! trailing separator — and the Linux case where the named root's parent is
//! searchable but not readable.

use std::{collections::hash_map::DefaultHasher, ffi::OsString, fs, hash::Hasher, io, path::Path};

use cap_std::{ambient_authority, fs::Dir};

use super::{super::authority::MAX_SYMLINK_TRAVERSALS, Walk, hash_names, input_hash};

/// Hash a listing's entry names through `directory` into one digest.
fn digest_names(directory: &Dir, logical: &Path, names: &[OsString]) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    let mut ancestors = Vec::new();
    let mut walk = Walk::new(&mut hasher, &mut ancestors);
    hash_names(directory, logical, names.to_vec(), &mut walk)?;
    Ok(hasher.finish())
}

/// The names `directory` lists, in whatever order the filesystem gave them.
fn names_of(directory: &Dir) -> io::Result<Vec<OsString>> {
    directory
        .entries()?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect()
}

/// Create `path` and the parent directories it needs.
fn create_dir(path: &Path) -> io::Result<()> { fs::create_dir_all(path) }

/// Create a relative symbolic link at `link` pointing at `target`.
fn symlink(target: &str, link: &Path) -> io::Result<()> { std::os::unix::fs::symlink(target, link) }

/// A relative link stays bound to the listed tree after its path is replaced.
///
/// The listing capability is opened while `inputs` exists. The directory is then
/// renamed away and a replacement with different bytes is created at the old
/// path. Resolving a relative link from the logical path would hash the
/// replacement's `data`; resolving it from the capability hashes the listed
/// tree both before and after. The replacement's own digest differs, so the
/// premise that the two trees are distinguishable is checked too.
#[test]
fn a_relative_link_stays_bound_to_the_listed_tree_after_replacement() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let inputs = temp.path().join("inputs");
    populate_linked_tree(&inputs, b"original")?;

    let capability = Dir::open_ambient_dir(&inputs, ambient_authority())?;
    let names = names_of(&capability)?;
    let before = digest_names(&capability, &inputs, &names)?;

    fs::rename(&inputs, temp.path().join("moved"))?;
    populate_linked_tree(&inputs, b"replacement")?;

    let after = digest_names(&capability, &inputs, &names)?;
    assert_eq!(
        before, after,
        "a relative link must resolve from the listing handle, not the logical path a replacement \
         now occupies"
    );
    let replacement = Dir::open_ambient_dir(&inputs, ambient_authority())?;
    let replacement_digest = digest_names(&replacement, &inputs, &names_of(&replacement)?)?;
    assert_ne!(
        before, replacement_digest,
        "the replacement tree must hash differently, or this case proves nothing"
    );
    Ok(())
}

/// A listed tree still hashes when its old path no longer exists at all.
///
/// The capability was opened before the directory was renamed, and no
/// replacement is left behind. Resolving either a relative target or the cycle
/// identity from the logical path would now fail with `NotFound`; both come
/// from the handle, so the digest stays the same as before the rename.
#[test]
fn a_listed_tree_still_hashes_when_its_old_path_is_gone() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let inputs = temp.path().join("inputs");
    populate_linked_tree(&inputs, b"original")?;

    let capability = Dir::open_ambient_dir(&inputs, ambient_authority())?;
    let names = names_of(&capability)?;
    let before = digest_names(&capability, &inputs, &names)?;

    fs::rename(&inputs, temp.path().join("moved"))?;

    let after = digest_names(&capability, &inputs, &names)?;
    assert_eq!(
        before, after,
        "a listed tree must hash from its handles even after its old path disappears"
    );
    Ok(())
}

/// Populate `root` with relative links, nested cycles and a link chain.
fn populate_linked_tree(root: &Path, data: &[u8]) -> io::Result<()> {
    let nested = root.join("sub").join("nested");
    create_dir(&nested)?;
    fs::write(root.join("data"), data)?;
    symlink("data", &root.join("link"))?;
    symlink("link", &root.join("chain"))?;
    symlink("sub", &root.join("dir-link"))?;
    symlink("../data", &root.join("sub").join("up"))?;
    symlink("..", &nested.join("back"))?;
    symlink(".", &nested.join("self"))
}

/// A relative link that climbs above the listed directory stays bound too.
///
/// `inputs/up` points at `../shared`, which is outside the listed directory.
/// The whole `before` directory holding both is renamed after the capability
/// is opened. Resolving the link from the logical path would look at the old
/// path, which no longer exists; resolving it from the handle follows `..` to
/// the renamed parent and reads the same bytes.
#[test]
fn a_relative_link_that_climbs_stays_bound_to_the_listed_tree() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let before_dir = temp.path().join("before");
    let after_dir = temp.path().join("after");
    let inputs = before_dir.join("inputs");
    create_dir(&inputs)?;
    fs::write(before_dir.join("shared"), b"shared")?;
    symlink("../shared", &inputs.join("up"))?;

    let capability = Dir::open_ambient_dir(&inputs, ambient_authority())?;
    let names = names_of(&capability)?;
    let before = digest_names(&capability, &inputs, &names)?;

    fs::rename(&before_dir, &after_dir)?;

    let after = digest_names(&capability, &inputs, &names)?;
    assert_eq!(
        before, after,
        "a climbing relative target must follow the capability's parent, not its old logical path"
    );
    Ok(())
}

/// A dangling relative link is a read error rather than a silent absence.
#[test]
fn a_dangling_relative_link_is_a_read_error() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let inputs = temp.path().join("inputs");
    create_dir(&inputs)?;
    symlink("missing", &inputs.join("dangling"))?;

    let error = input_hash(std::slice::from_ref(&inputs))
        .expect_err("a dangling relative link must not hash as an empty target");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "a dangling relative link must report absence: {error}"
    );
    Ok(())
}

/// A relative link loop terminates at the traversal bound.
#[test]
fn a_relative_link_loop_is_reported() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let inputs = temp.path().join("inputs");
    create_dir(&inputs)?;
    symlink("second", &inputs.join("first"))?;
    symlink("first", &inputs.join("second"))?;

    let error = input_hash(std::slice::from_ref(&inputs))
        .expect_err("a relative link loop must not resolve for ever");
    let baseline = fs::canonicalize(inputs.join("first"))
        .expect_err("a relative link loop must not resolve for ever");
    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a loop must preserve the operating system's loop code: {error}"
    );
    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a loop must be classified as the operating system classifies it: {error}"
    );
    assert_eq!(
        error.to_string(),
        baseline.to_string(),
        "the error must carry the baseline's loop message: {error}"
    );
    Ok(())
}

/// A stamp link to a chain of further links resolves up to the lookup bound.
///
/// The baseline read a stamp link with `std::fs::metadata`, which resolves the
/// whole path in one kernel lookup: `MAX_SYMLINK_TRAVERSALS` links in total
/// (40 on Linux, 32 on macOS). The stamp link itself is the first of them, so
/// one fewer further links resolve and that many report the loop. The control
/// at the resolving length proves the refusal comes from the bound and not
/// from the fixture, and the `std::fs::metadata` baseline on the stamp link
/// pins the boundary on the running platform.
#[test]
fn a_link_chain_counts_the_stamp_link_itself_against_the_bound() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let further_resolving = MAX_SYMLINK_TRAVERSALS - 1;
    let (within_target, within_stamp) = stamp_over_chain(&root, "within", further_resolving)?;

    assert_eq!(
        fs::metadata(&within_stamp)?.is_file(),
        within_target.is_file(),
        "the operating system resolves a stamp link followed by {further_resolving} further links"
    );
    input_hash(std::slice::from_ref(&within_stamp)).expect(
        "a stamp link followed by the resolving number of further links must hash its target",
    );

    let (_, beyond_stamp) = stamp_over_chain(&root, "beyond", MAX_SYMLINK_TRAVERSALS)?;

    let baseline = fs::metadata(&beyond_stamp)
        .expect_err("the operating system reports one link past the bound as a loop");
    let error = input_hash(std::slice::from_ref(&beyond_stamp))
        .expect_err("the resolver must count the stamp link itself against the bound");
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
    Ok(())
}

/// A chain split between the ancestor path and the named entry shares one
/// lookup budget, as the baseline's single `std::fs::metadata` did.
///
/// `root/anc/entry` names a regular file through a chain of symbolic links in
/// `anc` plus the link named `entry` itself. The baseline followed the whole
/// path in one lookup: `MAX_SYMLINK_TRAVERSALS - 1` links in `anc` plus the
/// `entry` link is exactly the bound and resolves, while one more link in
/// `anc` pushes the complete path past the bound and returns `ELOOP`. Here the
/// resolving case puts `MAX_SYMLINK_TRAVERSALS - 1` links in `anc`, so
/// `input_hash` must succeed for the whole path as the baseline does, and the
/// control with one more ancestor link must report the loop. That proves the
/// ancestor budget is not reset at the final name.
#[test]
fn a_named_entry_continues_the_ancestor_paths_lookup_budget() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let (within_target, within_entry) =
        chain_then_entry(&root, "within", MAX_SYMLINK_TRAVERSALS - 1)?;

    assert!(
        fs::metadata(&within_entry)?.is_file(),
        "std::fs::metadata resolves {MAX_SYMLINK_TRAVERSALS} total links in the path"
    );
    input_hash(std::slice::from_ref(&within_entry)).expect(
        "an entry reached through the lookup budget must hash as the baseline's metadata reads it",
    );
    let within_digest = input_hash(std::slice::from_ref(&within_entry))?;
    let direct_digest = input_hash(std::slice::from_ref(&within_target))?;
    assert_ne!(
        within_digest, direct_digest,
        "a named link root hashes its own name and provenance, not only the target's bytes"
    );

    let (_, beyond_entry) = chain_then_entry(&root, "beyond", MAX_SYMLINK_TRAVERSALS)?;
    let baseline = fs::metadata(&beyond_entry)
        .expect_err("std::fs::metadata reports the split chain past the bound as a loop");
    let error = input_hash(std::slice::from_ref(&beyond_entry))
        .expect_err("the entry's link must continue the ancestor path's link budget");
    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a split chain past the bound must keep the operating system's loop code: {error}"
    );
    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a split chain past the bound must be classified as a loop: {error}"
    );
    Ok(())
}

/// Build `root/<name>` holding `ancestor_links` links to a nested directory
/// whose `entry` link names the file `target`.
///
/// `ancestor` is a chain of `ancestor_links` symbolic links ending at `nest`;
/// `nest/entry` is a further link to `nest/target`. The returned entry path is
/// `root/anc/entry`, so links in the ancestor path and the final entry name
/// share the one path the baseline looked up. `root` must be canonical.
fn chain_then_entry(
    root: &Path,
    name: &str,
    ancestor_links: usize,
) -> io::Result<(std::path::PathBuf, std::path::PathBuf)> {
    let case = root.join(name);
    let nest = case.join("nest");
    fs::create_dir_all(&nest)?;
    let target = nest.join("target");
    fs::write(&target, b"x")?;
    symlink("target", &nest.join("entry"))?;
    let mut previous = nest.clone();
    for index in 0..ancestor_links {
        let link = case.join(format!("link{index}"));
        symlink(&previous.to_string_lossy(), &link)?;
        previous = link;
    }
    Ok((target, previous.join("entry")))
}

/// Build a directory named `name` holding `further` links to a file, and one
/// more link beside it naming the outermost link of that chain.
///
/// Returns the file and the outer link, so a caller can canonicalize or hash
/// the link and compare the answers. `root` must already be canonical.
fn stamp_over_chain(
    root: &Path,
    name: &str,
    further: usize,
) -> io::Result<(std::path::PathBuf, std::path::PathBuf)> {
    let directory = root.join(name);
    fs::create_dir(&directory)?;
    let target = directory.join("target");
    fs::write(&target, b"x")?;
    let mut previous = target.clone();
    for index in 0..further {
        let link = directory.join(format!("link{index}"));
        symlink(&previous.to_string_lossy(), &link)?;
        previous = link;
    }
    let outer = root.join(format!("{name}-stamp"));
    symlink(&previous.to_string_lossy(), &outer)?;
    Ok((target, outer))
}

/// A relative target spelled as a directory requires the target to be one.
#[test]
fn a_relative_target_with_a_trailing_separator_refuses_a_file() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let inputs = temp.path().join("inputs");
    create_dir(&inputs)?;
    fs::write(inputs.join("file"), b"data")?;
    symlink("file/", &inputs.join("alias"))?;

    let error = input_hash(std::slice::from_ref(&inputs))
        .expect_err("a relative target spelled `file/` must not hash a file");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotADirectory,
        "a trailing separator must keep requiring a directory: {error}"
    );
    Ok(())
}

/// Linux keeps hashing a named file whose parent is searchable but unreadable.
///
/// cap-std opens an ambient directory with `O_PATH` on Linux, which needs only
/// search permission on the parent, so the baseline's `std::fs` access is
/// preserved. On platforms where cap-std opens the parent for reading the same
/// case fails; ADR 0043 records that limitation.
#[cfg(target_os = "linux")]
#[test]
fn a_named_file_in_an_execute_only_parent_still_hashes() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir()?;
    let parent = temp.path().join("parent");
    fs::create_dir(&parent)?;
    let file = parent.join("input");
    fs::write(&file, b"Feature: one")?;
    let expected = input_hash(std::slice::from_ref(&file))?;

    fs::set_permissions(&parent, fs::Permissions::from_mode(0o111))?;
    // A privileged process ignores the mode, so only assert where the mode is
    // actually enforced. The permission probe runs before the mode is restored.
    let privileged = fs::read_dir(&parent).is_ok();
    let outcome = input_hash(std::slice::from_ref(&file));
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o755))?;
    if privileged {
        return Ok(());
    }
    let actual = outcome.expect(
        "Linux opens the named root's parent with O_PATH, which needs search permission only, so \
         an execute-only parent must still hash",
    );
    assert_eq!(
        actual, expected,
        "the digest must not depend on the parent's read permission"
    );
    Ok(())
}
