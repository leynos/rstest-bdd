//! Whether a record link's target is a directory, on Unix.
//!
//! `Path::is_dir` followed a record link wherever it went. The capability
//! cannot follow a link out of the store, so an outward target is decided by
//! the shared resolver, which must still enforce the operating system's search
//! check for a target spelled with a final `.`. The cases compare the resolver
//! with `Path::is_dir` for relative and absolute targets at a searchable and a
//! non-searchable directory mode, proving the mode is enforced first.

use std::{
    ffi::OsString,
    fs,
    io,
    path::{Path, PathBuf},
};

use cap_std::{ambient_authority, fs::Dir};

use super::record_directories_within;

/// Whether the link text reaches its directory by a relative or absolute path.
#[derive(Clone, Copy)]
enum Reach {
    /// `../locked` as seen from the store directory.
    Relative,
    /// The temporary root's absolute path to `locked`.
    Absolute,
}

/// One permission mode a record link is compared at.
struct Case {
    /// The mode set on `locked` before the compared calls.
    mode: u32,
    /// Whether a plain `../locked` link is a record directory at `mode`.
    expects_plain: bool,
    /// Whether `locked/` spelled with a final `.` is a record directory. It is
    /// a plain directory when search is allowed and is excluded when search is
    /// denied, even though the directory itself stays readable.
    expects_dotted: bool,
    /// Proves the process enforces `mode`, so the comparison is live.
    is_enforced: fn(&Path) -> bool,
}

/// Create a store holding a plain and a dot-spelled link to `locked`.
///
/// Both links reach `locked` through `reach`; the dotted one appends `/.` to
/// the target text so the operating system must search `locked` to resolve
/// it.
fn linked_store(reach: Reach) -> io::Result<(tempfile::TempDir, PathBuf, Dir)> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let store = root.join("store");
    let locked = root.join("locked");
    fs::create_dir(&store)?;
    fs::create_dir(&locked)?;
    let (plain, dotted) = match reach {
        Reach::Relative => (OsString::from("../locked"), OsString::from("../locked/.")),
        Reach::Absolute => (
            locked.clone().into_os_string(),
            OsString::from(format!("{}/.", locked.display())),
        ),
    };
    std::os::unix::fs::symlink(plain, store.join("plain"))?;
    std::os::unix::fs::symlink(dotted, store.join("dotted"))?;
    let opened = Dir::open_ambient_dir(&store, ambient_authority())?;
    Ok((temp, locked, opened))
}

/// Run `record_directories_within` while `locked` has `mode`, then restore it.
///
/// The baseline `Path::is_dir` for each link is taken while the mode is in
/// force too, so the comparison is against the same permissions.
fn compare_at_mode(
    store: &Dir,
    store_path: &Path,
    locked: &Path,
    case: &Case,
) -> io::Result<(bool, bool, bool, Vec<OsString>)> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(locked, fs::Permissions::from_mode(case.mode))?;
    let enforced = (case.is_enforced)(locked);
    let baseline_plain = store_path.join("plain").is_dir();
    let baseline_dotted = store_path.join("dotted").is_dir();
    let recorded = record_directories_within(store);
    fs::set_permissions(locked, fs::Permissions::from_mode(0o755))?;
    Ok((enforced, baseline_plain, baseline_dotted, recorded?))
}

/// Whether the process denies search on `path` for a missing child.
fn is_non_searchable(path: &Path) -> bool {
    matches!(
        fs::metadata(path.join("missing")),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied
    )
}

/// Whether the process denies read listing on `path` while search is allowed.
fn is_unlistable(path: &Path) -> bool {
    fs::read_dir(path).is_err()
        && fs::metadata(path.join("missing"))
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// A dot-spelled outward record target requires search permission.
///
/// The plain control link is a record directory at every mode, so a missing
/// dotted link is the final `.`'s search check rather than the permission
/// alone. A mode `0444` directory is readable but not searchable, so `locked/.`
/// is excluded as `Path::is_dir` excludes it; a mode `0111` directory is
/// searchable but not listable, so `locked/.` stays a record directory and the
/// later listing reports the read refusal, exactly as the baseline did.
#[rstest::rstest]
#[case::relative_search_denied(
    Reach::Relative,
    Case { mode: 0o444, expects_plain: true, expects_dotted: false, is_enforced: is_non_searchable }
)]
#[case::relative_unlistable(
    Reach::Relative,
    Case { mode: 0o111, expects_plain: true, expects_dotted: true, is_enforced: is_unlistable }
)]
#[case::absolute_search_denied(
    Reach::Absolute,
    Case { mode: 0o444, expects_plain: true, expects_dotted: false, is_enforced: is_non_searchable }
)]
#[case::absolute_unlistable(
    Reach::Absolute,
    Case { mode: 0o111, expects_plain: true, expects_dotted: true, is_enforced: is_unlistable }
)]
fn a_dot_spelled_record_target_requires_search_permission(
    #[case] reach: Reach,
    #[case] case: Case,
) -> io::Result<()> {
    let (_temp, locked, opened) = linked_store(reach)?;
    let store_path = locked.parent().expect("locked has a parent").join("store");
    let (enforced, baseline_plain, baseline_dotted, recorded) =
        compare_at_mode(&opened, &store_path, &locked, &case)?;
    assert_eq!(
        baseline_plain, case.expects_plain,
        "the baseline plain control must match the mode's expectation"
    );
    assert!(
        recorded.contains(&OsString::from("plain")),
        "the plain control link must stay a record directory: {recorded:?}"
    );
    if !enforced {
        return Ok(());
    }
    assert_eq!(
        baseline_dotted, case.expects_dotted,
        "the baseline must agree with the mode's search expectation"
    );
    assert_eq!(
        recorded.contains(&OsString::from("dotted")),
        baseline_dotted,
        "the dot-spelled link must be classified as Path::is_dir classifies it: {recorded:?}"
    );
    Ok(())
}
