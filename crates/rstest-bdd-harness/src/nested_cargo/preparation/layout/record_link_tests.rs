//! Whether a record link's target is a directory, on Unix.
//!
//! `Path::is_dir` followed a record link wherever it went. The capability
//! cannot follow a link out of the store, so an outward target is decided by
//! the shared resolver, which must still enforce the operating system's search
//! check for a target spelled with a final `.`. A readable but non-searchable
//! directory is therefore not a record directory for `../locked/.`, while
//! `../locked` alone still is one.

use std::{ffi::OsString, fs, io, path::Path};

use cap_std::{ambient_authority, fs::Dir};

use super::record_directories_within;

/// Give `path` the mode `mode` while `run` executes, then restore it.
///
/// The mode is restored even when `run` fails, so the temporary tree can
/// always be removed.
fn with_mode<T>(path: &Path, mode: u32, run: impl FnOnce() -> T) -> io::Result<T> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    let outcome = run();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(outcome)
}

/// Whether this process enforces the denied search mode on `path`.
fn enforces_search_denial(path: &Path) -> bool {
    matches!(
        fs::metadata(path.join("missing")),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied
    )
}

/// A record link to `locked/.` is not a record directory when search is denied.
///
/// The control `../locked` is a record directory at the same mode, so the
/// refusal can only come from the final `.`'s search check. A privileged
/// process ignores the mode, so the listing is asserted only where the mode is
/// enforced; the control assertion runs first either way.
#[test]
fn a_dot_spelled_record_target_requires_search_permission() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let store = root.join("store");
    let locked = root.join("locked");
    fs::create_dir(&store)?;
    fs::create_dir(&locked)?;
    std::os::unix::fs::symlink("../locked/.", store.join("dotted"))?;
    std::os::unix::fs::symlink("../locked", store.join("plain"))?;
    let opened = Dir::open_ambient_dir(&store, ambient_authority())?;

    let recorded = with_mode(&locked, 0o444, || record_directories_within(&opened))??;
    assert!(
        recorded.contains(&OsString::from("plain")),
        "the plain control link must stay a record directory: {recorded:?}"
    );
    if !enforces_search_denial(&locked) {
        return Ok(());
    }
    assert!(
        !recorded.contains(&OsString::from("dotted")),
        "a non-searchable directory spelled with a final dot must be excluded: {recorded:?}"
    );
    Ok(())
}
