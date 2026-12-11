//! The fingerprint records a per-unit store holds directly.
//!
//! Cargo 1.100.0 moved every unit into `<profile>/build/<pkg>/<hash>/`, with a
//! `fingerprint` directory beside its `out`. That store belongs to one unit, so
//! its records are files directly inside it. The classic `.fingerprint` store
//! holds a *directory* per unit instead, and a reader written for that shape
//! found no directories in a per-unit store, recorded nothing, and let the
//! removal of a record pass. These cases use the shape Cargo writes.

use std::fs;

use super::{preparation_with_new_layout, profile_of, write_per_unit_store, write_units};
use crate::nested_cargo::{
    PreparationSummary,
    ensure_prepared_building,
    preparation::artefacts::record,
    prepare_now,
};

/// The per-unit store the new-layout fixture writes, relative to the profile.
const STORE: &str = "build/unit/0123456789abcdef/fingerprint";

#[test]
fn a_per_unit_stores_own_files_are_recorded() -> std::io::Result<()> {
    let (_directory, preparation) = preparation_with_new_layout(&[("unit", "rlib")])?;
    let recorded = record(&preparation)?;
    let names = recorded.first().expect("the fixture describes one profile");
    for record_file in ["lib-unit", "lib-unit.json", "dep-lib-unit"] {
        let expected = format!("{STORE}/{record_file}");
        assert!(
            names.contains(&expected),
            "{expected} is a record Cargo reads and must be in the stamp: {names:?}"
        );
    }
    Ok(())
}

#[test]
fn removing_one_record_from_a_per_unit_store_fails_the_gate() -> std::io::Result<()> {
    // The unit's compiled output survives, and so does a second unit with a
    // store of its own, so the profile stays structurally usable throughout.
    // Only the recorded names can report that one record has gone.
    let (_directory, preparation) = preparation_with_new_layout(&[("unit", "rlib")])?;
    let profile = profile_of(&preparation)?;
    let other = profile.join("build/other/fedcba9876543210");
    write_units(&other.join("out"), &[("other", "rlib")])?;
    write_per_unit_store(&other.join("fingerprint"), "other")?;

    prepare_now(&preparation, || Ok(PreparationSummary::default()))?;
    ensure_prepared_building(&preparation, true, || {
        panic!("a just-prepared family must be reused")
    })?;

    fs::remove_file(profile.join(STORE).join("lib-unit"))?;
    assert!(
        profile
            .join("build/unit/0123456789abcdef/out/libunit.rlib")
            .is_file(),
        "the unit's output must survive, or this is not the record case"
    );

    let error = ensure_prepared_building(&preparation, true, || {
        panic!("a timed test must never prepare")
    })
    .expect_err("a removed fingerprint record must fail the gate");
    assert!(
        error.to_string().contains("lib-unit"),
        "the refusal must name the record that went: {error}"
    );
    Ok(())
}

/// A unit record in the profile root itself is listed.
///
/// A `.d` file directly in the profile makes the discovery walk record the
/// profile as a unit directory. The relative path below the profile handle is
/// then empty, and reopening it must mean the root handle rather than an empty
/// name the operating system rejects.
#[test]
fn a_unit_record_in_the_profile_root_is_listed() -> std::io::Result<()> {
    let profile = tempfile::tempdir()?;
    fs::write(profile.path().join("unit.d"), b"dep-info")?;
    fs::write(profile.path().join("libunit.rlib"), b"unit")?;
    let root = super::super::super::authority::open_dir(profile.path())?;
    let layout = super::super::super::layout::Layout {
        units: vec![profile.path().to_path_buf()],
        fingerprints: Vec::new(),
    };

    let names = super::super::recording::recorded_names(&root, profile.path(), &layout, &[])?;

    assert!(
        names.contains(&"libunit.rlib".to_owned()),
        "a root-level unit's output must be recorded: {names:?}"
    );
    Ok(())
}

/// A record directory linked to another tree is read through the boundary.
///
/// Discovery accepts a symbolic link whose target is a directory, including
/// one outside the store. The store capability refuses to follow that link, so
/// recording must resolve it through the authority boundary, as the baseline
/// did, instead of declaring the store unreadable.
#[cfg(unix)]
#[test]
fn an_outward_record_directory_link_is_read_through_the_boundary() -> std::io::Result<()> {
    let outside = tempfile::tempdir()?;
    let profile = tempfile::tempdir()?;
    let store = profile.path().join(".fingerprint");
    fs::create_dir_all(&store)?;
    let records = outside.path().join("unit-0123456789abcdef");
    fs::create_dir_all(&records)?;
    fs::write(records.join("lib-unit"), b"record")?;
    std::os::unix::fs::symlink(&records, store.join("unit-0123456789abcdef"))?;
    let root = super::super::super::authority::open_dir(profile.path())?;
    let layout = super::super::super::layout::Layout {
        units: Vec::new(),
        fingerprints: vec![store],
    };

    let names = super::super::recording::recorded_names(&root, profile.path(), &layout, &[])?;

    assert!(
        names.contains(&".fingerprint/unit-0123456789abcdef/lib-unit".to_owned()),
        "a record reached through an outward link must be recorded: {names:?}"
    );
    Ok(())
}

/// An outward record link is read from the handle that listed it.
///
/// The profile is moved after its handle is opened and a replacement is put at
/// the logical path. Recording through the handle must list the original
/// tree's link target; reopening the logical path would read the replacement.
#[cfg(unix)]
#[test]
fn an_outward_record_link_is_read_from_the_handle_that_listed_it() -> std::io::Result<()> {
    let outside = tempfile::tempdir()?;
    let original = outside.path().join("original");
    fs::create_dir_all(&original)?;
    fs::write(original.join("lib-original"), b"record")?;
    let replacement = outside.path().join("replacement");
    fs::create_dir_all(&replacement)?;
    fs::write(replacement.join("lib-replacement"), b"record")?;

    let profile = tempfile::tempdir()?;
    let store = profile.path().join(".fingerprint");
    fs::create_dir_all(&store)?;
    std::os::unix::fs::symlink(&original, store.join("unit-0123456789abcdef"))?;
    let root = super::super::super::authority::open_dir(profile.path())?;
    let layout = super::super::super::layout::Layout {
        units: Vec::new(),
        fingerprints: vec![store],
    };

    let moved = outside.path().join("moved-profile");
    fs::rename(profile.path(), &moved)?;
    fs::create_dir_all(profile.path().join(".fingerprint"))?;
    std::os::unix::fs::symlink(
        &replacement,
        profile.path().join(".fingerprint/unit-0123456789abcdef"),
    )?;

    let names = super::super::recording::recorded_names(&root, profile.path(), &layout, &[])?;

    assert!(
        names.contains(&".fingerprint/unit-0123456789abcdef/lib-original".to_owned()),
        "the link in the listed tree must be read: {names:?}"
    );
    assert!(
        !names.iter().any(|name| name.contains("lib-replacement")),
        "the replacement profile must not contribute: {names:?}"
    );
    Ok(())
}
