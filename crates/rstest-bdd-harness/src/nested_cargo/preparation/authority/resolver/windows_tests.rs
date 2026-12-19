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

use super::{split_volume, verbatim_spelling, volume_root, windows::normalized_spelling};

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

/// A handle reports the root of the volume holding its directory.
///
/// Windows root-relative link targets are anchored at this root, so the query
/// must return the same volume root `std::fs::canonicalize` names for the
/// directory.
#[test]
fn a_handle_reports_the_volume_root_of_its_directory() {
    let directory = tempfile::tempdir().expect("temp dir");
    let nested = directory.path().join("nested");
    std::fs::create_dir(&nested).expect("nested directory");
    let opened = Dir::open_ambient_dir(&nested, ambient_authority()).expect("open the nested dir");

    let root = volume_root(&opened).expect("the handle must name its volume root");
    let canonical = std::fs::canonicalize(&nested).expect("the operating system resolves it");
    let (expected, _) = split_volume(&canonical).expect("the canonical path has a volume root");

    assert_eq!(
        root, expected,
        "the handle's volume root must match the volume containing the directory"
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
