//! Windows comparisons for a stamp link whose target is a directory.
//!
//! The regression verifies that an absolute directory-symbolic-link target
//! spelled with a trailing separator keeps that separator in its stored
//! reparse data, replaces the resolved directory with a regular file between
//! resolution and the read, and compares the capability's answer with
//! `std::fs::read_to_string` for the same replaced tree. The baseline
//! resolves the stored path with the separator attached, so it requires a
//! directory and refuses the replacement. The refusal codes need not match:
//! the capability opens the name without the separator and checks the opened
//! handle's directory attribute, while the operating system applies its
//! directory-symbolic-link type check as the path is walked; the contract is
//! that neither accepts the replacement as a stamp.

use std::{ffi::OsStr, fs, io, path::PathBuf};

use super::{
    super::authority,
    Fingerprint,
    file::matching_stamp_within_after_resolve,
    render,
    write_stamp,
};

/// The fingerprint text every case reads the stamp against.
fn fingerprint_of(text: &str) -> Fingerprint { Fingerprint(text.to_owned()) }

/// The stamp name the outward link is stored under.
const STAMP_NAME: &str = ".unit.rstest-bdd-prepared";

/// A Windows directory stamp target retains its separator through the read.
///
/// The link's stored target is checked first, so a platform that dropped the
/// trailing separator would fail before the replacement comparison could
/// pass. The closure then replaces the resolved directory with a regular file
/// holding a matching stamp between resolution and the read, and the
/// capability's refusal is compared with `std::fs::read_to_string` for the
/// same replaced tree.
#[test]
fn a_directory_stamp_target_retains_its_requirement_through_the_windows_read() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let preparation = root.path().join("preparation");
    let shared = root.path().join("shared");
    fs::create_dir_all(&preparation)?;
    fs::create_dir_all(&shared)?;
    let target = shared.join("stamp");
    fs::create_dir(&target)?;
    let spelling = PathBuf::from(format!("{}\\", target.display()));
    let link = preparation.join(STAMP_NAME);
    std::os::windows::fs::symlink_dir(&spelling, &link)?;

    let stored = fs::read_link(&link)?;
    let stored_text = stored.to_string_lossy();
    assert!(
        stored_text.ends_with('\\') || stored_text.ends_with('/'),
        "the stored link target must retain the trailing separator: {stored_text}"
    );
    assert_eq!(
        stored.file_name(),
        Some(OsStr::new("stamp")),
        "the stored link target must still name the stamp directory: {stored_text}"
    );

    let directory = authority::open_dir(&preparation)?;
    let baseline = fs::read_to_string(&link);
    assert!(
        baseline.is_err(),
        "the setup must have a directory target the baseline cannot read"
    );

    let fingerprint = fingerprint_of("version: 2\ntoolchain: release: 1.88.0\n");
    let replacement = root.path().join("replacement");
    write_stamp(&replacement, &render(&fingerprint, &[]))?;

    let found = matching_stamp_within_after_resolve(
        &directory,
        OsStr::new(STAMP_NAME),
        &fingerprint,
        || {
            fs::remove_dir(&target).expect("remove the resolved directory");
            fs::rename(&replacement, &target).expect("replace it with a stamp file");
        },
    );
    let replaced_baseline = fs::read_to_string(&link);
    replaced_baseline.expect_err(
        "the baseline must refuse a regular file that replaced the directory the target required",
    );
    found.expect_err("a replacement file must not be accepted as the stamp");
    Ok(())
}
