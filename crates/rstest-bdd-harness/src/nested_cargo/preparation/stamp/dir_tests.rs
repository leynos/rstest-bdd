//! Baseline comparisons for a stamp link whose target is a directory.
//!
//! A capability on Linux opens a directory with `O_PATH`, which needs only
//! search permission on the parent, so the resolved directory target is named
//! below its open parent and opened for reading the way
//! `std::fs::read_to_string` opens it. These Linux cases compare the refusal
//! with the baseline for a readable directory (`EISDIR`), a readable but
//! non-searchable directory (`EISDIR`), an unreadable directory (`EACCES`),
//! and a target that ends in `.` so the operating system must search the
//! directory it follows (`EACCES` for a non-searchable directory), proving
//! the process's permission mode is enforced before comparing.

#[cfg(target_os = "linux")]
use std::{
    fs,
    io,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

#[cfg(target_os = "linux")]
use super::{Fingerprint, matching_stamp};

/// The fingerprint text every case reads the stamp against.
#[cfg(target_os = "linux")]
fn fingerprint_of(text: &str) -> Fingerprint { Fingerprint(text.to_owned()) }

/// A stamp link pointing at a directory and the trees holding it.
#[cfg(target_os = "linux")]
struct LinkedDirectory {
    _root: tempfile::TempDir,
    target: PathBuf,
    link: PathBuf,
}

/// Whether a link's target is written relative to the preparation directory.
///
/// The relative target reaches the shared directory as `../shared`; the
/// absolute one is anchored at the temporary root and names `shared/stamp`.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum LinkSpelling {
    /// The absolute path of the shared directory's `stamp`.
    Absolute,
    /// `../shared/stamp` as seen from the preparation directory.
    Relative,
}

/// How a link's target ends, after the directory name.
///
/// A trailing separator requires the target to be a directory; a final `.`
/// also makes the operating system search the directory it follows.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum Suffix {
    /// The directory name with nothing after it.
    None,
    /// The directory name followed by `/`.
    Slash,
    /// The directory name followed by `/.`.
    Dot,
}

/// Create a preparation directory whose stamp links to a fresh directory.
///
/// The relative spelling reaches the target through the preparation
/// directory's parent, so the comparison exercises the handle-bound parent
/// step; the absolute one runs from the volume root. `suffix` appends `/` or
/// `/.` to the link text, which makes the operating system require the
/// directory or search it before resolving. Both spellings name the same
/// directory, and the caller's link text decides which permissions are checked
/// along the way.
#[cfg(target_os = "linux")]
fn linked_directory(spelling: LinkSpelling, suffix: Suffix) -> io::Result<LinkedDirectory> {
    let root = tempfile::tempdir()?;
    let preparation = root.path().join("preparation");
    let shared = root.path().join("shared");
    fs::create_dir(&preparation)?;
    fs::create_dir(&shared)?;
    let target = shared.join("stamp");
    fs::create_dir(&target)?;
    let link = preparation.join(".unit.rstest-bdd-prepared");
    let text = match (spelling, suffix) {
        (LinkSpelling::Absolute, Suffix::None) => target.clone(),
        (LinkSpelling::Absolute, Suffix::Slash) => PathBuf::from(format!("{}/", target.display())),
        (LinkSpelling::Absolute, Suffix::Dot) => target.join("."),
        (LinkSpelling::Relative, Suffix::None) => PathBuf::from("../shared/stamp"),
        (LinkSpelling::Relative, Suffix::Slash) => PathBuf::from("../shared/stamp/"),
        (LinkSpelling::Relative, Suffix::Dot) => PathBuf::from("../shared/stamp/."),
    };
    std::os::unix::fs::symlink(text, &link)?;
    Ok(LinkedDirectory {
        _root: root,
        target,
        link,
    })
}

/// One permission mode a directory stamp link is compared at.
#[cfg(target_os = "linux")]
struct DirectoryCase {
    /// The directory mode set before the compared reads.
    mode: u32,
    /// The raw refusal the baseline must report at `mode`.
    expected: rustix::io::Errno,
    /// Whether the process enforces `mode`, proving the comparison is live.
    is_enforced: fn(&Path) -> bool,
    /// The case name used in assertion messages.
    context: &'static str,
}

/// Compare the capability read and the baseline for `linked` at the case's mode.
///
/// The directory starts at `0o755` so it can be created and linked first. When
/// the case's probe reports the mode is enforced the refusals are compared; a
/// privileged process ignores the mode, so no comparison runs there. The mode
/// is always restored before returning so the temporary tree can be removed.
#[cfg(target_os = "linux")]
fn compare_at_mode(linked: &LinkedDirectory, case: &DirectoryCase) -> io::Result<()> {
    fs::set_permissions(&linked.target, fs::Permissions::from_mode(case.mode))?;
    let is_enforced = (case.is_enforced)(&linked.target);
    let baseline = fs::read_to_string(&linked.link);
    let actual = matching_stamp(&linked.link, &fingerprint_of("version: 2\n"));
    fs::set_permissions(&linked.target, fs::Permissions::from_mode(0o755))?;
    if !is_enforced {
        return Ok(());
    }
    let baseline = baseline.expect_err("the baseline must refuse the directory stamp");
    assert_eq!(
        baseline.raw_os_error(),
        Some(case.expected.raw_os_error()),
        "{}: the baseline must report the expected refusal",
        case.context
    );
    let Err(error) = actual else {
        panic!(
            "{}: the directory stamp must be reported as a read failure",
            case.context
        );
    };
    assert_eq!(
        error.kind(),
        baseline.kind(),
        "{}: the refusal must keep the baseline's kind: {error}",
        case.context
    );
    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "{}: the refusal must keep the baseline's raw code: {error}",
        case.context
    );
    assert_eq!(
        error.to_string(),
        baseline.to_string(),
        "{}: the refusal must carry the baseline's message: {error}",
        case.context
    );
    Ok(())
}

/// Whether the process enforces the non-searchable mode `0444` on `target`.
///
/// Searching a directory whose mode denies search reports `PermissionDenied`
/// for any name beneath it, including one that does not exist; a privileged
/// process reports `NotFound` instead, so `PermissionDenied` proves the mode
/// took effect.
#[cfg(target_os = "linux")]
fn is_non_searchable(target: &Path) -> bool {
    matches!(
        fs::metadata(target.join("missing")),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied
    )
}

/// Whether the process refuses to list `target` at mode `000`.
///
/// A readable directory's refusal does not depend on a denied search mode, so
/// its case uses [`always_enforced`] instead.
#[cfg(target_os = "linux")]
fn is_unreadable(target: &Path) -> bool { fs::read_dir(target).is_err() }

/// The probe for a case whose refusal does not depend on a denied mode.
#[cfg(target_os = "linux")]
fn always_enforced(_: &Path) -> bool { true }

/// A stamp link to a directory refuses as `std::fs::read_to_string` does.
///
/// Each case pins one permission mode and link spelling against the baseline:
/// a readable directory fails on the read with `EISDIR` (raw code 21 on
/// Linux); a readable but non-searchable directory also fails on the read
/// with `EISDIR` when named without a final `.`; an unreadable directory fails
/// the open with `EACCES`; and a target ending in `.` makes the operating
/// system search the directory it follows, so a non-searchable directory
/// fails with `EACCES` for both the relative `../shared/stamp/.` and absolute
/// spellings. The named read must keep those checks without reopening the
/// replaceable logical path.
#[cfg(target_os = "linux")]
#[rstest::rstest]
#[case::readable_directory(
    LinkSpelling::Absolute,
    Suffix::None,
    DirectoryCase {
        mode: 0o755,
        expected: rustix::io::Errno::ISDIR,
        is_enforced: always_enforced,
        context: "readable directory",
    }
)]
#[case::readable_directory_separator(
    LinkSpelling::Absolute,
    Suffix::Slash,
    DirectoryCase {
        mode: 0o755,
        expected: rustix::io::Errno::ISDIR,
        is_enforced: always_enforced,
        context: "readable directory with trailing separator",
    }
)]
#[case::unreadable_directory(
    LinkSpelling::Absolute,
    Suffix::None,
    DirectoryCase {
        mode: 0o000,
        expected: rustix::io::Errno::ACCESS,
        is_enforced: is_unreadable,
        context: "unreadable directory",
    }
)]
#[case::non_searchable_directory(
    LinkSpelling::Absolute,
    Suffix::None,
    DirectoryCase {
        mode: 0o444,
        expected: rustix::io::Errno::ISDIR,
        is_enforced: is_non_searchable,
        context: "non-searchable directory",
    }
)]
#[case::relative_dot(
    LinkSpelling::Relative,
    Suffix::Dot,
    DirectoryCase {
        mode: 0o444,
        expected: rustix::io::Errno::ACCESS,
        is_enforced: is_non_searchable,
        context: "relative non-searchable directory with final dot",
    }
)]
#[case::absolute_dot(
    LinkSpelling::Absolute,
    Suffix::Dot,
    DirectoryCase {
        mode: 0o444,
        expected: rustix::io::Errno::ACCESS,
        is_enforced: is_non_searchable,
        context: "absolute non-searchable directory with final dot",
    }
)]
#[case::relative_separator(
    LinkSpelling::Relative,
    Suffix::Slash,
    DirectoryCase {
        mode: 0o444,
        expected: rustix::io::Errno::ISDIR,
        is_enforced: is_non_searchable,
        context: "relative non-searchable directory with trailing separator",
    }
)]
#[case::absolute_separator(
    LinkSpelling::Absolute,
    Suffix::Slash,
    DirectoryCase {
        mode: 0o444,
        expected: rustix::io::Errno::ISDIR,
        is_enforced: is_non_searchable,
        context: "absolute non-searchable directory with trailing separator",
    }
)]
#[case::relative_unreadable_separator(
    LinkSpelling::Relative,
    Suffix::Slash,
    DirectoryCase {
        mode: 0o000,
        expected: rustix::io::Errno::ACCESS,
        is_enforced: is_unreadable,
        context: "relative unreadable directory with trailing separator",
    }
)]
fn a_stamp_link_to_a_directory_matches_the_baseline_refusal(
    #[case] spelling: LinkSpelling,
    #[case] suffix: Suffix,
    #[case] case: DirectoryCase,
) -> io::Result<()> {
    let linked = linked_directory(spelling, suffix)?;
    compare_at_mode(&linked, &case)
}
