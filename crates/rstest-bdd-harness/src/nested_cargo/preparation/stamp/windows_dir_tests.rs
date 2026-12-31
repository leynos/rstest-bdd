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

use camino::{Utf8Path, Utf8PathBuf};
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

/// Where the trailing separator of one comparison's link target sits.
#[derive(Clone, Copy)]
enum Separator {
    /// The stamp link itself stores the directory spelling with a separator.
    OnTarget,
    /// The stamp link names an intermediate link whose target has one.
    OnOutward,
}

/// Where the stamp link reaches the directory that is later replaced.
#[derive(Clone, Copy)]
enum Reach {
    /// Through an intermediate link naming the directory.
    Direct,
    /// Through further absolute links before the intermediate link.
    Chain,
}

/// The directories and links one replacement comparison works on.
struct Fixture {
    /// The temporary root the replacement stamp is built under.
    root: tempfile::TempDir,
    /// The capability root holding the outward stamp link.
    directory: Dir,
    /// The link whose target is read as the stamp.
    link: PathBuf,
    /// The real directory the stamp link reaches, replaced by the closure.
    stamp: PathBuf,
    /// The text of the link that stores the directory spelling.
    stored_text: String,
}

impl Fixture {
    /// Build a tree whose stamp link `STAMP_NAME` reaches the real directory
    /// `stamp` with a trailing separator in its stored targets.
    ///
    /// A [`Reach::Direct`] stamp link stores the absolute directory spelling
    /// itself, `stamp\`. A [`Reach::Chain`] stamp link names `alias` through
    /// its absolute path; `alias` stores the absolute path `stamp-link`, which
    /// stores `stamp\` when the separator is [`Separator::OnOutward`]. When it
    /// is [`Separator::OnTarget`], the stamp link's own stored target is
    /// `alias\` and `stamp-link` stores the directory plainly, putting the
    /// separator on the initial spelling behind one absolute hop.
    fn new(reach: Reach, separator: Separator) -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let preparation = root.path().join("preparation");
        let shared = root.path().join("shared");
        fs::create_dir_all(&preparation)?;
        fs::create_dir_all(&shared)?;
        let stamp = shared.join("stamp");
        fs::create_dir(&stamp)?;
        let plain = Self::plain_spelling(&stamp);
        let marked = Self::absolute_spelling(&stamp);
        let link = preparation.join(STAMP_NAME);

        let checked = match (reach, separator) {
            (Reach::Direct, _) => {
                std::os::windows::fs::symlink_dir(&marked, &link)?;
                link.clone()
            }
            (Reach::Chain, Separator::OnOutward) => {
                let outward = shared.join("stamp-link");
                std::os::windows::fs::symlink_dir(&marked, &outward)?;
                let alias = shared.join("alias");
                std::os::windows::fs::symlink_dir(&Self::absolute_spelling(&outward), &alias)?;
                std::os::windows::fs::symlink_dir(&alias, &link)?;
                outward
            }
            (Reach::Chain, Separator::OnTarget) => {
                let outward = shared.join("stamp-link");
                std::os::windows::fs::symlink_dir(&plain, &outward)?;
                let alias = shared.join("alias");
                std::os::windows::fs::symlink_dir(&marked, &alias)?;
                std::os::windows::fs::symlink_dir(&Self::absolute_spelling(&alias), &link)?;
                alias
            }
        };

        // `PathBuf` equality normalizes a trailing separator, so the stored
        // reparse data is compared as raw text to prove the separator survived.
        let stored_text = fs::read_link(&checked)?
            .into_os_string()
            .into_string()
            .map_err(|_| io::Error::other("the stored link target is not UTF-8"))?;
        assert!(
            stored_text.ends_with('\\') || stored_text.ends_with('/'),
            "the link that stores the directory spelling must retain its trailing separator: {stored_text}"
        );
        assert_eq!(
            stored_text,
            marked.as_str(),
            "the link must store the exact spelling the case built"
        );
        let metadata = fs::symlink_metadata(&stamp)?;
        assert!(
            metadata.file_type().is_dir(),
            "the stored target must be a real directory the baseline cannot read: {metadata:?}"
        );
        let directory = authority::open_dir(&preparation)?;
        let baseline = fs::read_to_string(&link);
        assert!(
            baseline.is_err(),
            "the setup must have a directory target the baseline cannot read: {stored_text}"
        );
        Ok(Self {
            root,
            directory,
            link,
            stamp,
            stored_text,
        })
    }

    /// The text spelling of `path` without a trailing separator.
    ///
    /// The temporary directories are UTF-8, and comparing the stored link text
    /// with the spelling the case built only needs the text form.
    fn plain_spelling(path: &Path) -> Utf8PathBuf {
        let spelling = Utf8Path::from_path(path).expect("the temporary path is UTF-8");
        let trimmed = spelling.as_str().trim_end_matches(['\\', '/']);
        Utf8PathBuf::from(trimmed)
    }

    /// The absolute spelling of `path` with a trailing separator.
    fn absolute_spelling(path: &Path) -> Utf8PathBuf {
        Utf8Path::from_path(path)
            .expect("the temporary path is UTF-8")
            .join("\\")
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
/// The stamp link stores the absolute directory spelling itself, and the
/// stored raw target is checked before the replacement comparison so a
/// platform that dropped the trailing separator fails first.
#[test]
fn a_directory_stamp_target_retains_its_requirement_through_the_windows_read() -> io::Result<()> {
    let fixture = Fixture::new(Reach::Direct, Separator::OnTarget)?;
    fixture.compare_after_replacement()
}

/// A directory requirement recorded while following an absolute chain holds.
///
/// The stamp link reaches `alias`, which is stored with the absolute path of
/// `stamp-link`, and `stamp-link` stores the directory with a trailing
/// separator, so the requirement appears only while the chain is followed.
#[test]
fn a_directory_requirement_inside_an_absolute_stamp_target_chain_holds() -> io::Result<()> {
    let fixture = Fixture::new(Reach::Chain, Separator::OnOutward)?;
    fixture.compare_after_replacement()
}

/// An entry-spelling requirement survives following an absolute target.
///
/// The stamp link itself stores `alias\` behind one absolute hop, so the
/// requirement is on its own initial target spelling, while `stamp-link`
/// below it stores the directory plainly.
#[test]
fn an_entry_spelling_requirement_survives_an_absolute_hop() -> io::Result<()> {
    let fixture = Fixture::new(Reach::Chain, Separator::OnTarget)?;
    fixture.compare_after_replacement()
}
