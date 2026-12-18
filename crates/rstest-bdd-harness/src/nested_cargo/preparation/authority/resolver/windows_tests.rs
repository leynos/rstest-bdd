//! Checks for the Windows spelling code, which only a Windows host compiles.
//!
//! The verbatim prefix is the part of the resolver that cannot be exercised on
//! Unix, and the configuration roots that reach the digest depend on it. These
//! cases pin both the drive and UNC forms against the strings the operating
//! system returns, so the Windows lanes validate the conversion directly
//! instead of only through the equality property.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use cap_std::{ambient_authority, fs::Dir};

use super::{split_volume, verbatim_spelling, windows::normalized_spelling};

/// A capability-opened handle reports the operating system's own spelling.
///
/// This is the end-to-end check for the FFI path: the resolver hands the
/// handle it already holds to `GetFinalPathNameByHandleW`, and the result must
/// equal `std::fs::canonicalize` for the same directory. A short-name or
/// mixed-case spelling would differ here if the fallback were used instead.
#[test]
fn a_capability_handle_reports_the_operating_system_spelling() {
    let directory = tempfile::tempdir().expect("temp dir");
    let parent_path = directory
        .path()
        .parent()
        .expect("the temp dir has a parent");
    let parent = Dir::open_ambient_dir(parent_path, ambient_authority()).expect("open the parent");

    let normalized = normalized_spelling(&parent, directory.path());
    let expected =
        std::fs::canonicalize(directory.path()).expect("the operating system resolves it");

    assert_eq!(
        normalized, expected,
        "the handle's normalized path must match std::fs::canonicalize"
    );
}

/// A drive path splits at its root and respells with the verbatim marker.
#[test]
fn a_drive_path_respells_verbatim() {
    let (root, rest) = split_volume(Path::new(r"C:\work\crate")).expect("a drive root");

    assert_eq!(root, PathBuf::from(r"C:\"), "the root is the volume");
    assert_eq!(
        rest,
        vec![OsString::from("work"), OsString::from("crate")],
        "the components below the root keep their order"
    );
    assert_eq!(
        verbatim_spelling(PathBuf::from(r"C:\work\crate")),
        PathBuf::from(r"\\?\C:\work\crate"),
        "a drive path gains the verbatim prefix"
    );
}

/// A UNC path splits at its share root and respells through `UNC`.
#[test]
fn a_unc_path_respells_verbatim() {
    let (root, rest) = split_volume(Path::new(r"\\server\share\dir")).expect("a share root");

    assert_eq!(
        root,
        PathBuf::from(r"\\server\share\"),
        "the root is the share"
    );
    assert_eq!(
        rest,
        vec![OsString::from("dir")],
        "the component below the share is kept"
    );
    assert_eq!(
        verbatim_spelling(PathBuf::from(r"\\server\share\dir")),
        PathBuf::from(r"\\?\UNC\server\share\dir"),
        "a UNC path gains the verbatim UNC prefix"
    );
}

/// A final `.` is cancelled lexically, so it does not require a directory.
///
/// `std::fs::canonicalize(r"file\.")` names the file on Windows; the resolver
/// must not impose the Unix directory requirement there.
#[test]
fn a_final_dot_does_not_require_a_directory() {
    assert!(
        !super::super::requires_directory(Path::new(r"file\.")),
        "a final `.` is removed by Win32 path normalization"
    );
    assert!(
        !super::super::requires_directory(Path::new("file/.")),
        "both separators are equivalent on Windows"
    );
}
