//! Tests for the survivor predicates that judge the recorded paths.
//!
//! A recorded artefact is a file, not merely any entry at the path: a missing
//! path and a directory sitting at a recorded file path must both count as
//! losses so a weaker predicate cannot report a survivor that cannot be used.

use std::fs;

use super::{all_paths_present, missing_paths};

#[test]
fn a_surviving_file_is_present_and_not_missing() -> std::io::Result<()> {
    let dir = tempfile::tempdir().expect("a fixture profile directory");
    fs::write(dir.path().join("unit.rlib"), b"artefact")?;
    let recorded = vec![String::from("unit.rlib")];

    assert_eq!(
        missing_paths(dir.path(), &recorded),
        Vec::<String>::new(),
        "a recorded file that exists must not be reported missing"
    );
    assert!(
        all_paths_present(dir.path(), &recorded),
        "a recorded file that exists must count as present"
    );
    Ok(())
}

#[test]
fn a_missing_path_is_reported_missing() {
    let dir = tempfile::tempdir().expect("a fixture profile directory");
    let recorded = vec![String::from("unit.rlib")];

    assert_eq!(
        missing_paths(dir.path(), &recorded),
        recorded,
        "an absent recorded path must be reported missing"
    );
    assert!(
        !all_paths_present(dir.path(), &recorded),
        "an absent recorded path must not count as present"
    );
}

#[test]
fn a_directory_at_a_recorded_file_path_is_a_loss() -> std::io::Result<()> {
    let dir = tempfile::tempdir().expect("a fixture profile directory");
    fs::create_dir(dir.path().join("unit.rlib"))?;
    let recorded = vec![String::from("unit.rlib")];

    assert_eq!(
        missing_paths(dir.path(), &recorded),
        recorded,
        "a directory at a recorded file path must be reported missing"
    );
    assert!(
        !all_paths_present(dir.path(), &recorded),
        "a directory at a recorded file path must not count as a survivor"
    );
    Ok(())
}
