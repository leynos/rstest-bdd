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
    /// itself, `stamp\`. A [`Reach::Chain`] stamp link names `alias`, which
    /// stores the plain absolute path of `stamp-link`; `stamp-link` stores
    /// `stamp\` for [`Separator::OnOutward`], so the requirement appears only
    /// while the chain is followed. For [`Separator::OnTarget`] the stamp link
    /// itself stores `alias\`, while `alias` points plainly through
    /// `stamp-link` to the unmarked directory, so the requirement exists only
    /// in the stamp link's initial target spelling.
    fn new(reach: Reach, separator: Separator) -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let preparation = root.path().join("preparation");
        let shared = root.path().join("shared");
        fs::create_dir_all(&preparation)?;
        fs::create_dir_all(&shared)?;
        let stamp = shared.join("stamp");
        fs::create_dir(&stamp)?;
        let link = preparation.join(STAMP_NAME);
        let check = Self::build_links(&shared, &link, reach, separator)?;
        let mut fixture = Self::verify_setup(&preparation, &link, &stamp, check)?;
        fixture.root = root;
        Ok(fixture)
    }

    /// Create the links the case needs and say what the stored-target check
    /// must find.
    ///
    /// The returned tuple is the link to inspect, the raw target text it must
    /// store, and the fixture entry that target must name.
    fn build_links(
        shared: &Path,
        link: &Path,
        reach: Reach,
        separator: Separator,
    ) -> io::Result<(PathBuf, Utf8PathBuf, &'static str)> {
        let stamp = shared.join("stamp");
        let plain = Self::plain_spelling(&stamp)?;
        let marked = Self::marked_spelling(&stamp)?;
        let outward = shared.join("stamp-link");
        let alias = shared.join("alias");
        match (reach, separator) {
            (Reach::Direct, _) => {
                std::os::windows::fs::symlink_dir(&marked, link)?;
                Ok((link.to_path_buf(), marked, "stamp"))
            }
            (Reach::Chain, Separator::OnOutward) => {
                std::os::windows::fs::symlink_dir(&marked, &outward)?;
                std::os::windows::fs::symlink_dir(Self::plain_spelling(&outward)?, &alias)?;
                std::os::windows::fs::symlink_dir(&alias, link)?;
                Ok((outward, marked, "stamp"))
            }
            (Reach::Chain, Separator::OnTarget) => {
                std::os::windows::fs::symlink_dir(&plain, &outward)?;
                std::os::windows::fs::symlink_dir(Self::plain_spelling(&outward)?, &alias)?;
                let marked_alias = Self::marked_spelling(&alias)?;
                std::os::windows::fs::symlink_dir(&marked_alias, link)?;
                Ok((link.to_path_buf(), marked_alias, "alias"))
            }
        }
    }

    /// Check the stored link data, the directory and the baseline read.
    fn verify_setup(
        preparation: &Path,
        link: &Path,
        stamp: &Path,
        (checked, expected, named): (PathBuf, Utf8PathBuf, &str),
    ) -> io::Result<Self> {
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
            expected.as_str(),
            "the link must store the exact spelling the case built"
        );
        assert_eq!(
            fs::read_link(&checked)?
                .file_name()
                .and_then(|name| name.to_str()),
            Some(named),
            "the stored target must name the fixture entry: {stored_text}"
        );
        let metadata = fs::symlink_metadata(stamp)?;
        assert!(
            metadata.file_type().is_dir(),
            "the stored target must be a real directory the baseline cannot read: {metadata:?}"
        );
        let directory = authority::open_dir(preparation)?;
        let baseline = fs::read_to_string(link);
        assert!(
            baseline.is_err(),
            "the setup must have a directory target the baseline cannot read: {stored_text}"
        );
        Ok(Self {
            // Replaced by the real root once the checks pass.
            root: tempfile::tempdir()?,
            directory,
            link: link.to_path_buf(),
            stamp: stamp.to_path_buf(),
            stored_text,
        })
    }

    /// The text spelling of `path` without a trailing separator.
    ///
    /// A path the platform cannot represent as UTF-8 is an error rather than
    /// a panic, so a shared fixture never aborts a fallible setup.
    fn plain_spelling(path: &Path) -> io::Result<Utf8PathBuf> {
        let spelling = Utf8Path::from_path(path).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the temporary path is not UTF-8: {}", path.display()),
            )
        })?;
        Ok(Utf8PathBuf::from(
            spelling.as_str().trim_end_matches(['\\', '/']),
        ))
    }

    /// The text spelling of `path` with a trailing separator appended.
    ///
    /// The separator is added to the raw text rather than through `join`,
    /// which on Windows treats a root-relative argument as replacing everything
    /// after the drive prefix.
    fn marked_spelling(path: &Path) -> io::Result<Utf8PathBuf> {
        let plain = Self::plain_spelling(path)?;
        Ok(Utf8PathBuf::from(format!("{}\\", plain.as_str())))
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
/// The stamp link itself stores `alias\`, so the requirement is only on its
/// own initial target spelling; `alias` points plainly through `stamp-link`
/// to the unmarked directory.
#[test]
fn an_entry_spelling_requirement_survives_an_absolute_hop() -> io::Result<()> {
    let fixture = Fixture::new(Reach::Chain, Separator::OnTarget)?;
    fixture.compare_after_replacement()
}
