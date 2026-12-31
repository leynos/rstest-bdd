//! Windows comparisons for a stamp link whose target is a directory.
//!
//! The regression verifies that an absolute directory-symbolic-link target
//! spelled with a trailing separator keeps that separator in its stored
//! reparse data, that the chain through it still requires a directory, that
//! the resolved directory is replaced with a regular file between resolution
//! and the read, and that the capability's answer is compared with
//! `std::fs::read_to_string` for the same replaced tree. The baseline
//! resolves the stored path with the separator attached, so it requires a
//! directory and refuses the replacement. The refusal codes need not match:
//! the capability opens the name without the separator and checks the opened
//! handle's directory attribute, while the operating system applies its
//! directory-symbolic-link type check as the path is walked; the contract is
//! that neither accepts the replacement as a stamp.

use std::{
    cell::Cell,
    ffi::OsStr,
    fs,
    io,
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;

use super::{
    super::authority,
    Fingerprint,
    file::matching_stamp_within_after_resolve,
    render,
    write_stamp,
};

/// The fingerprint text every case reads the stamp against.
fn fingerprint_of(text: &str) -> Fingerprint { Fingerprint(text.to_owned()) }

/// The stamp name each outward link is stored under.
const STAMP_NAME: &str = ".unit.rstest-bdd-prepared";

/// The directories and links one replacement comparison works on.
struct Fixture {
    /// The temporary root the replacement stamp is built under.
    root: tempfile::TempDir,
    /// The capability root holding the outward stamp link.
    directory: Dir,
    /// The link whose target is read as the stamp.
    link: PathBuf,
    /// The real directory the outward link reaches, replaced by the closure.
    stamp: PathBuf,
    /// The text stored as the outward link's target.
    stored_text: String,
}

impl Fixture {
    /// Build a tree whose outward stamp link reaches `stamp` through a chain.
    ///
    /// `spelling` spells the absolute target of the outward link
    /// `stamp-link`, which points at the real directory `stamp`. The stamp link
    /// `STAMP_NAME` names `stamp-link` directly, or, when `chain_name` is
    /// `Some`, a directory link of that name pointing at the absolute path
    /// `stamp-link`, so the stamp link reaches the directory through a chain
    /// of absolute targets.
    fn new(spelling: impl Fn(&Path) -> PathBuf, chain_name: Option<&str>) -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let preparation = root.path().join("preparation");
        let shared = root.path().join("shared");
        fs::create_dir_all(&preparation)?;
        fs::create_dir_all(&shared)?;
        let stamp = shared.join("stamp");
        fs::create_dir(&stamp)?;
        let stored = spelling(&stamp);
        assert!(
            stored.is_absolute(),
            "the outward link must store an absolute target: {}",
            stored.display()
        );
        let outward = shared.join("stamp-link");
        std::os::windows::fs::symlink_dir(&stored, &outward)?;

        let link = preparation.join(STAMP_NAME);
        let entry = match chain_name {
            Some(name) => {
                let alias = shared.join(name);
                std::os::windows::fs::symlink_dir(&outward, &alias)?;
                alias
            }
            None => outward.clone(),
        };
        std::os::windows::fs::symlink_dir(&entry, &link)?;

        // `PathBuf` equality normalizes a trailing separator, so the stored
        // reparse data is compared as raw text to prove the separator survived.
        let stored_raw = fs::read_link(&outward)?.into_os_string();
        let stored_text = stored_raw.to_string_lossy().into_owned();
        assert!(
            stored_text.ends_with('\\') || stored_text.ends_with('/'),
            "the outward link's stored target must retain the trailing separator: {stored_text}"
        );
        assert_eq!(
            stored_raw,
            stored.into_os_string(),
            "the outward link must store the exact spelling the case built"
        );
        let expected_name = match chain_name {
            Some(name) => name.to_owned(),
            None => "stamp-link".to_owned(),
        };
        let entry_name = fs::read_link(&link)?.file_name().map(OsStr::to_owned);
        assert_eq!(
            entry_name,
            Some(OsStr::new(&expected_name).to_owned()),
            "the stamp link must name its chain entry, not the directory: {stored_text}"
        );
        let directory = authority::open_dir(&preparation)?;
        let baseline = fs::read_to_string(&link);
        assert!(
            baseline.is_err(),
            "the setup must have a directory target the baseline cannot read"
        );
        Ok(Self {
            root,
            directory,
            link,
            stamp,
            stored_text,
        })
    }

    /// Replace the resolved directory between resolution and the read, then
    /// compare the capability's refusal with the baseline's.
    fn compare_after_replacement(&self) -> io::Result<()> {
        let fingerprint = fingerprint_of("version: 2\ntoolchain: release: 1.88.0\n");
        let replacement = self.root.path().join("replacement");
        write_stamp(&replacement, &render(&fingerprint, &[]))?;
        let replaced = Cell::new(false);

        let found = matching_stamp_within_after_resolve(
            &self.directory,
            OsStr::new(STAMP_NAME),
            &fingerprint,
            || {
                fs::remove_dir(&self.stamp).expect("remove the resolved directory");
                fs::rename(&replacement, &self.stamp).expect("replace it with a stamp file");
                replaced.set(true);
            },
        );
        assert!(
            replaced.get(),
            "the replacement hook must run between resolution and the read: {}",
            self.stored_text
        );
        let metadata = fs::symlink_metadata(&self.stamp)?;
        assert!(
            metadata.file_type().is_file(),
            "the resolved directory must now be a regular file: {metadata:?}"
        );
        let replaced_baseline = fs::read_to_string(&self.link);
        replaced_baseline.expect_err(
            "the baseline must refuse a regular file that replaced the directory the target required",
        );
        found.expect_err("a replacement file must not be accepted as the stamp");
        Ok(())
    }
}

/// A Windows directory stamp target retains its separator through the read.
///
/// The link's stored target is checked first, so a platform that dropped the
/// trailing separator would fail before the comparison could pass.
#[test]
fn a_directory_stamp_target_retains_its_requirement_through_the_windows_read() -> io::Result<()> {
    let fixture = Fixture::new(
        |stamp| PathBuf::from(format!("{}\\", stamp.display())),
        None,
    )?;
    fixture.compare_after_replacement()
}

/// A directory requirement inside the chain of an absolute stamp target holds.
///
/// The stamp link reaches a link that is absolute while the outward link it
/// names, and the outward link stores the directory with a trailing
/// separator. The requirement is recorded while the chain is followed, not
/// only from the first spelling, so the read after resolution must still
/// refuse the replacement.
#[test]
fn a_directory_requirement_inside_an_absolute_stamp_target_chain_holds() -> io::Result<()> {
    let fixture = Fixture::new(
        |stamp| PathBuf::from(format!("{}\\", stamp.display())),
        Some("alias"),
    )?;
    fixture.compare_after_replacement()
}
