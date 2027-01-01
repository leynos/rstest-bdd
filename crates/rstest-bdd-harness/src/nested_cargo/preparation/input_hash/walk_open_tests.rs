//! Checks that a directory replaced by a link before the walk opens it is
//! followed as a link and charged to the walk's link budget.
//!
//! The input walk classifies a directory with `symlink_metadata` and then
//! opens it. These cases replace the directory between those steps through the
//! test-only `before_entry_open` hook, so the open window is exercised
//! deterministically at the input-walk boundary rather than only in the
//! resolver. A classified regular file is read through the same no-follow
//! open, so a file replaced by a link in the read window is covered here too.

use std::{
    collections::hash_map::DefaultHasher,
    ffi::OsString,
    fs,
    hash::Hasher,
    io,
    os::unix::fs::symlink,
    path::Path,
};

use cap_std::{ambient_authority, fs::Dir};

use super::{Walk, hash_names};
use crate::nested_cargo::preparation::authority::{MAX_SYMLINK_TRAVERSALS, loop_error};

/// Hash `names` below `directory` through a walk whose directory open is
/// preceded by `hook`.
fn digest_names_with_hook(
    directory: &Dir,
    logical: &Path,
    names: &[&str],
    hook: Option<Box<dyn FnMut() -> io::Result<()>>>,
) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    let mut ancestors = Vec::new();
    let mut walk = Walk::new(&mut hasher, &mut ancestors);
    if let Some(hook) = hook {
        walk.set_before_entry_open(hook);
    }
    let names: Vec<OsString> = names.iter().map(OsString::from).collect();
    hash_names(directory, logical, names, &mut walk)?;
    Ok(hasher.finish())
}

/// A directory replaced by a link in the open window hashes as the link tree.
///
/// The component is a real directory with its own data when the walk classifies
/// it. The hook then renames it away and leaves a relative link to another
/// directory there. The refused open discovers the link, so the walk hashes it
/// as a link: the digest matches a steady tree whose component is the same
/// link, and differs from the original directory's digest.
#[test]
fn a_directory_replaced_by_a_link_before_its_open_hashes_as_a_link() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    fs::write(original.join("data"), b"original")?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    fs::write(target.join("data"), b"replacement")?;
    let moved = root.join("moved");
    let capability = Dir::open_ambient_dir(&root, ambient_authority())?;

    let before = digest_names_with_hook(&capability, &root, &["component"], None)?;

    let original_hook = original.clone();
    let moved_hook = moved.clone();
    let hook = Box::new(move || {
        fs::rename(&original_hook, &moved_hook)?;
        symlink("target", &original_hook)?;
        Ok(())
    });
    let after = digest_names_with_hook(&capability, &root, &["component"], Some(hook))?;

    assert_ne!(
        before, after,
        "the replacement link must not hash as the original directory"
    );

    let control = tempfile::tempdir()?;
    let control_root = fs::canonicalize(control.path())?;
    let control_target = control_root.join("target");
    fs::create_dir(&control_target)?;
    fs::write(control_target.join("data"), b"replacement")?;
    symlink("target", control_root.join("component"))?;
    let control_dir = Dir::open_ambient_dir(&control_root, ambient_authority())?;
    let expected = digest_names_with_hook(&control_dir, &control_root, &["component"], None)?;

    assert_eq!(
        after, expected,
        "a directory replaced by a link before its open must hash as the steady link tree"
    );
    Ok(())
}

/// A replacement chain past the lookup budget reports the loop at the walk.
///
/// The component is replaced with a link into a chain of
/// `MAX_SYMLINK_TRAVERSALS - 1` links ending at a directory whose `data` is a
/// further link. Reopening the replaced path for `data` spends the component
/// link, the chain and the final link - one link past the kernel's bound, so
/// `std::fs::metadata` returns `ELOOP`. The walk must charge the substituted
/// component link and reach the same refusal instead of hashing the file as a
/// plain `open_dir` would.
#[test]
fn a_replaced_directory_chain_past_the_lookup_budget_keeps_the_loop_error() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("component");
    fs::create_dir(&original)?;
    let chain = root.join("chain");
    let target = chain.join("target");
    fs::create_dir_all(&target)?;
    fs::write(target.join("real"), b"x")?;
    symlink("real", target.join("data"))?;
    let last = MAX_SYMLINK_TRAVERSALS - 1;
    for index in (0..last).rev() {
        let next = if index + 1 == last {
            "target".to_string()
        } else {
            format!("link{}", index + 1)
        };
        symlink(&next, chain.join(format!("link{index}")))?;
    }
    let moved = root.join("moved");
    let capability = Dir::open_ambient_dir(&root, ambient_authority())?;

    digest_names_with_hook(&capability, &root, &["component"], None)?;

    let original_hook = original.clone();
    let moved_hook = moved.clone();
    let hook = Box::new(move || {
        fs::rename(&original_hook, &moved_hook)?;
        symlink("chain/link0", &original_hook)?;
        Ok(())
    });
    let error = digest_names_with_hook(&capability, &root, &["component"], Some(hook))
        .expect_err("the walk must refuse the replaced chain as a loop");
    let baseline = fs::metadata(original.join("data"))
        .expect_err("the operating system refuses the replaced chain as a loop");

    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a replaced chain past the bound must keep the operating system's loop code: {error}"
    );
    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a replaced chain past the bound must be classified as a loop: {error}"
    );
    Ok(())
}

/// A regular file replaced by a link in the read window is hashed as a link.
///
/// The hook replaces a classified file with a relative link whose target is a
/// directory holding a different file. The no-follow file open refuses the
/// link, so the walk reclassifies the entry as a link and hashes the link
/// target rather than reading through it as if it were still the original
/// file. The digest must equal a steady tree containing the same link.
#[test]
fn a_file_replaced_by_a_link_before_its_read_is_hashed_as_a_link() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let original = root.join("entry");
    fs::write(&original, b"original")?;
    let target_dir = root.join("target");
    fs::create_dir(&target_dir)?;
    fs::write(target_dir.join("entry"), b"replacement")?;
    let moved = root.join("moved");
    let capability = Dir::open_ambient_dir(&root, ambient_authority())?;

    let before = digest_names_with_hook(&capability, &root, &["entry"], None)?;

    let original_hook = original.clone();
    let moved_hook = moved.clone();
    let hook = Box::new(move || {
        fs::rename(&original_hook, &moved_hook)?;
        symlink("target/entry", &original_hook)?;
        Ok(())
    });
    let after = digest_names_with_hook(&capability, &root, &["entry"], Some(hook))?;

    assert_ne!(
        before, after,
        "the replacement link must not hash as the original regular file"
    );

    let control = tempfile::tempdir()?;
    let control_root = fs::canonicalize(control.path())?;
    let control_target = control_root.join("target");
    fs::create_dir(&control_target)?;
    fs::write(control_target.join("entry"), b"replacement")?;
    symlink("target/entry", control_root.join("entry"))?;
    let control_dir = Dir::open_ambient_dir(&control_root, ambient_authority())?;
    let expected = digest_names_with_hook(&control_dir, &control_root, &["entry"], None)?;

    assert_eq!(
        after, expected,
        "a file replaced by a link before its read must hash as the steady link tree"
    );
    Ok(())
}

/// A link target replaced by an in-capability link after resolution is counted.
///
/// The link `entry` resolves to the regular file `target/real`. The hook runs
/// after that file is classified and before the no-follow open, replacing it
/// with a link to `target/chain/link0`, a chain of
/// `MAX_SYMLINK_TRAVERSALS - 1` links ending at a regular file. With the hook
/// the complete baseline lookup follows the entry link, the replacement link
/// and the chain - one link past the kernel's bound - and reports the
/// platform's loop error. The walk must charge the replacement link rather
/// than following it through the uncounted open, and report the same loop
/// error. Without the hook both succeed.
#[test]
fn a_final_link_target_replaced_by_a_link_after_resolution_is_counted() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let target = root.join("target");
    fs::create_dir(&target)?;
    let real = target.join("real");
    fs::write(&real, b"x")?;
    let chain = target.join("chain");
    let end = chain.join("end");
    fs::create_dir_all(&end)?;
    fs::write(end.join("real"), b"y")?;
    let last = MAX_SYMLINK_TRAVERSALS - 1;
    for index in (0..last).rev() {
        let next = if index + 1 == last {
            "end/real".to_string()
        } else {
            format!("link{}", index + 1)
        };
        symlink(&next, chain.join(format!("link{index}")))?;
    }
    symlink("target/real", root.join("entry"))?;
    let moved = root.join("moved");
    let capability = Dir::open_ambient_dir(&root, ambient_authority())?;

    // Before the replacement the path is within the bound and both agree.
    digest_names_with_hook(&capability, &root, &["entry"], None)?;
    fs::metadata(root.join("entry"))?;

    let real_hook = real.clone();
    let moved_hook = moved.clone();
    let hook = Box::new(move || {
        fs::rename(&real_hook, &moved_hook)?;
        symlink("chain/link0", &real_hook)?;
        Ok(())
    });
    let replaced = digest_names_with_hook(&capability, &root, &["entry"], Some(hook));
    let baseline = fs::metadata(root.join("entry"));
    let error = replaced.expect_err("the walk must refuse the replaced final link as a loop");
    let baseline = baseline.expect_err("the operating system refuses the replaced chain as a loop");
    let loop_code = loop_error().raw_os_error();

    assert_eq!(
        baseline.raw_os_error(),
        loop_code,
        "the baseline must report the platform's loop error: {baseline}"
    );
    assert_eq!(
        error.raw_os_error(),
        loop_code,
        "the walk must report the platform's loop error: {error}"
    );
    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a replaced final link past the bound must be classified as a loop: {error}"
    );
    Ok(())
}
