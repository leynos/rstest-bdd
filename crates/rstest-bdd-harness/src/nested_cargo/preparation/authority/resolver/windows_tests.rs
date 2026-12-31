//! Checks for the Windows spelling code, which only a Windows host compiles.
//!
//! The verbatim prefix is the part of the resolver that cannot be exercised on
//! Unix, and the configuration roots that reach the digest depend on it. These
//! cases pin both the drive and UNC forms against the strings the operating
//! system returns, so the Windows lanes validate the conversion directly
//! instead of only through the equality property.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use cap_std::{ambient_authority, fs::Dir};

use super::{split_volume, verbatim_spelling, volume_root, windows::normalized_spelling};

/// A capability-opened handle reports the operating system's own spelling.
///
/// This is the end-to-end check for the FFI path: the resolver hands the
/// handle it already holds to `GetFinalPathNameByHandleW`, and the result must
/// equal `std::fs::canonicalize` for the same directory. The spelling the
/// resolver created is kept as a control, and the query then names the
/// directory with every ASCII letter's case flipped. The component spelling
/// fallback differs from the canonical path for the flipped query, so only a
/// real handle query can produce the expected answer.
#[test]
fn a_capability_handle_reports_the_operating_system_spelling() {
    use std::io::ErrorKind;

    let directory = tempfile::tempdir().expect("temp dir");
    let parent_path = directory.path();
    let parent = Dir::open_ambient_dir(parent_path, ambient_authority()).expect("open the parent");
    let mixed = parent_path.join("MixedCaseSpelling");
    fs::create_dir(&mixed).expect("create the mixed-case directory");

    let original = normalized_spelling(&parent, &mixed);
    let expected = fs::canonicalize(&mixed).expect("the operating system resolves it");
    assert_eq!(
        original, expected,
        "the spelling used to create the directory is the control for the query"
    );

    let flipped = mixed.with_file_name(flip_ascii_case("MixedCaseSpelling"));
    let fallback = verbatim_spelling(flipped.clone());
    let canonical = match fs::canonicalize(&flipped) {
        Ok(canonical) => canonical,
        // A case-sensitive volume cannot resolve the flipped spelling at all.
        Err(error) if error.kind() == ErrorKind::NotFound => return,
        Err(error) => panic!("the flipped query failed for another reason: {error}"),
    };
    assert_ne!(
        fallback, canonical,
        "the component spelling fallback must differ from the canonical path for the flipped query"
    );

    let normalized = normalized_spelling(&parent, &flipped);
    assert_eq!(
        normalized, canonical,
        "the handle's normalized path must match std::fs::canonicalize for a different casing"
    );
}

/// Flip the ASCII letter case of `name`, for a query with different casing.
fn flip_ascii_case(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_ascii_uppercase() {
                character.to_ascii_lowercase()
            } else {
                character.to_ascii_uppercase()
            }
        })
        .collect()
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

/// A directory-spelled file keeps `NotADirectory` at the requested component.
///
/// The input walk sends a root spelled `file/` to `resolve_dir_counting`,
/// which opens the final component as the requested directory. Windows
/// reports a missing descendant of a file as absence, so interior components
/// keep that conversion, but the baseline lookup of the directory spelling
/// itself is refused with `NotADirectory` and that refusal must stand.
#[test]
fn a_directory_spelled_file_keeps_not_a_directory() {
    use std::io::ErrorKind;

    let directory = tempfile::tempdir().expect("temp dir");
    let root = fs::canonicalize(directory.path()).expect("canonical root");
    let file = root.join("file");
    fs::write(&file, b"x").expect("write the file");

    let mut traversals = 0;
    let error = super::resolve_dir_counting(
        &PathBuf::from(format!("{}/", file.display())),
        &mut traversals,
    )
    .err()
    .expect("a file spelled as a directory must be refused");
    assert_eq!(
        error.kind(),
        ErrorKind::NotADirectory,
        "the directory spelling must keep the operating system's refusal: {error}"
    );

    let mut traversals = 0;
    let nested = super::resolve_dir_counting(&file.join("nested"), &mut traversals)
        .err()
        .expect("a descendant of a file cannot be opened");
    assert_eq!(
        nested.kind(),
        ErrorKind::NotFound,
        "an interior non-directory must keep the Windows absence kind: {nested}"
    );
}
