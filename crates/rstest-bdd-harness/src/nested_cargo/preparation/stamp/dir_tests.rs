//! Baseline comparisons for a stamp link whose target is a directory.
//!
//! A capability on Linux opens a directory with `O_PATH`, which needs only
//! search permission on the parent, so the resolved directory target is named
//! below its open parent and opened for reading the way
//! `std::fs::read_to_string` opens it. These Linux cases compare the refusal
//! with the baseline for a readable directory (`EISDIR`), a readable but
//! non-searchable directory (`EISDIR`), and an unreadable directory (`EACCES`),
//! proving the process's permission mode is enforced before comparing.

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
    _preparation: tempfile::TempDir,
    _shared: tempfile::TempDir,
    target: PathBuf,
    link: PathBuf,
}

/// Create a preparation directory with its stamp linked to a fresh directory.
#[cfg(target_os = "linux")]
fn linked_directory() -> io::Result<LinkedDirectory> {
    let preparation = tempfile::tempdir()?;
    let shared = tempfile::tempdir()?;
    let target = shared.path().join("stamp");
    fs::create_dir(&target)?;
    let link = preparation.path().join(".unit.rstest-bdd-prepared");
    std::os::unix::fs::symlink(&target, &link)?;
    Ok(LinkedDirectory {
        _preparation: preparation,
        _shared: shared,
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

/// An outward stamp link to a readable directory refuses as `std::fs` does.
///
/// A readable directory fails on the read with `EISDIR` (raw code 21 on
/// Linux). A synthetic `IsADirectory` would drop the code, and building the
/// error without opening the target would miss the permission refusals the
/// companion cases check.
#[cfg(target_os = "linux")]
#[test]
fn an_outward_stamp_link_to_a_directory_matches_the_baseline_refusal() -> io::Result<()> {
    let linked = linked_directory()?;
    compare_at_mode(
        &linked,
        &DirectoryCase {
            mode: 0o755,
            expected: rustix::io::Errno::ISDIR,
            is_enforced: |_| true,
            context: "readable directory",
        },
    )
}

/// An unreadable directory target reports the permission refusal.
///
/// Linux opens a directory capability with `O_PATH`, which needs only search
/// permission on the parent, so a directory whose own mode denies read still
/// resolves. Reading it through the open parent must fail with the `EACCES`
/// `std::fs::read_to_string` reports, not with the `EISDIR` of a readable
/// directory.
#[cfg(target_os = "linux")]
#[test]
fn an_outward_stamp_link_to_an_unreadable_directory_matches_the_baseline_refusal() -> io::Result<()>
{
    let linked = linked_directory()?;
    compare_at_mode(
        &linked,
        &DirectoryCase {
            mode: 0o000,
            expected: rustix::io::Errno::ACCESS,
            is_enforced: |target| fs::read_dir(target).is_err(),
            context: "unreadable directory",
        },
    )
}

/// A readable but non-searchable directory target refuses as the baseline does.
///
/// Opening `.` through a directory handle requires search permission, so a
/// directory whose mode allows reading but denies search would report `EACCES`
/// through the handle-relative open, while `std::fs::read_to_string` opens the
/// directory for reading and fails on the read with `EISDIR`. Opening the
/// directory's own name below its parent keeps the baseline answer.
#[cfg(target_os = "linux")]
#[test]
fn an_outward_stamp_link_to_a_non_searchable_directory_matches_the_baseline_refusal()
-> io::Result<()> {
    let linked = linked_directory()?;
    compare_at_mode(
        &linked,
        &DirectoryCase {
            mode: 0o444,
            expected: rustix::io::Errno::ISDIR,
            is_enforced: |target| {
                matches!(
                    fs::metadata(target.join("missing")),
                    Err(error) if error.kind() == io::ErrorKind::PermissionDenied
                )
            },
            context: "non-searchable directory",
        },
    )
}
