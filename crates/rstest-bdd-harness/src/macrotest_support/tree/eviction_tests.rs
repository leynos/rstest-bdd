//! Eviction coverage for the artefacts a `TrybuildTree` family vouches for.
//!
//! The shared trybuild root and a family's optional sibling target are
//! recorded in the same stamp. These cases drive a real stamp through the real
//! gate and the unconditional preparation, so an eviction is shown at the
//! boundary that decides rather than compared as a hash.

use std::{cell::Cell, ffi::OsStr, fs};

use super::TrybuildTree;
use crate::nested_cargo;

#[test]
fn an_edit_beneath_the_target_directory_refuses_the_stamp_through_the_gate() {
    // The end-to-end half of the input-hash cases in the sibling `tests`
    // module: it drives a real stamp through the real gate rather than
    // comparing two hashes. A fingerprint that happened to change while the
    // gate compared something else would pass the hash assertion and still
    // admit a stale tree, so the refusal has to be shown at the boundary that
    // decides.
    let workspace = tempfile::tempdir().expect("workspace dir");
    let root = fs::canonicalize(workspace.path()).expect("resolved workspace");
    let crate_root = root.join("crates/under-test");
    fs::create_dir_all(&crate_root).expect("crate dir");
    fs::write(root.join("Cargo.toml"), "[workspace]\n").expect("manifest");

    let between = root.join("target/tests/trybuild");
    let between_cargo = between.join(".cargo");
    fs::create_dir_all(&between_cargo).expect("nested cargo dir");
    let between_config = between_cargo.join("config.toml");
    fs::write(
        &between_config,
        "[build]\nrustflags = [\"-Copt-level=1\"]\n",
    )
    .expect("nested config");

    let generated = between.join("under-test");
    fs::create_dir_all(&generated).expect("generated crate");
    // The gate judges a family by the units its profile holds, so the
    // generated crate needs the shape a real nested build leaves behind.
    write_pristine_profile(&generated);

    let tree = TrybuildTree::new(&crate_root, "under-test", "family", "variant");
    let cargo_home = Some(OsStr::new("cargo-home"));

    // Prepare a family whose inputs are the ones discovery reports, and stamp
    // it through the unconditional entry point the preparation test uses.
    let prepared = tree
        .scratch_preparation(&generated, cargo_home)
        .expect("the scratch family");
    nested_cargo::prepare_now(
        &prepared,
        || Ok(nested_cargo::PreparationSummary::default()),
    )
    .expect("the preparation should stamp the family");

    // A timed case against the same tree is admitted while nothing changed.
    admit(&prepared).expect("an unchanged tree must pass the gate");

    // Edit the configuration the old walk could not see, and the same timed
    // case must now refuse rather than build inside its own deadline.
    fs::write(
        &between_config,
        "[build]\nrustflags = [\"-Copt-level=2\"]\n",
    )
    .expect("edited nested config");
    let refreshed = tree
        .scratch_preparation(&generated, cargo_home)
        .expect("the refreshed family");
    let refused = admit(&refreshed).expect_err("an edited configuration must refuse the stamp");
    assert_eq!(refused.kind(), std::io::ErrorKind::NotFound);
}

/// Judge `preparation` the way a timed `nextest` case does.
///
/// A timed case may not build: if the stamp is refused it has already lost the
/// deadline it exists to protect. The panic makes that a test failure rather
/// than a silent cold build inside the assertion.
fn admit(preparation: &nested_cargo::Preparation) -> std::io::Result<()> {
    nested_cargo::ensure_prepared_building(preparation, true, || {
        panic!("a timed case must not prepare its own family")
    })
    .map(|_outcome| ())
}

/// Write the compiled units the gate requires into `crate_root`'s profile.
///
/// A family is admissible only when the profile beneath it holds the units the
/// stamp records, so a fixture that wrote none would be refused for missing
/// artefacts rather than for the fingerprint this case is about. The shape is
/// the one rustc leaves: a `.d` record paired with the unit it describes.
fn write_pristine_profile(crate_root: &std::path::Path) {
    let profile = crate_root.join("target/debug");
    let deps = profile.join("deps");
    fs::create_dir_all(&deps).expect("deps dir");
    fs::create_dir_all(profile.join(".fingerprint/unit-hash")).expect("fingerprint dir");
    fs::write(
        profile.join(".fingerprint/unit-hash/unit"),
        b"fingerprint record",
    )
    .expect("fingerprint record");
    fs::write(deps.join("unit.d"), b"dep-info").expect("dep info");
    fs::write(deps.join("libunit.rlib"), b"unit").expect("compiled unit");
}

#[test]
fn an_evicted_sibling_target_is_refused_until_preparation_rewarms_it() {
    // The contract the sibling target exists for: an eviction of the target a
    // timed check compiles into must not be admitted on the strength of the
    // shared tree's stamp. Admission refuses, the unconditional preparation
    // runs its closure again, and the next admission succeeds.
    let workspace = tempfile::tempdir().expect("workspace dir");
    let root = fs::canonicalize(workspace.path()).expect("resolved workspace");
    let crate_root = root.join("crates/under-test");
    fs::create_dir_all(&crate_root).expect("crate dir");
    fs::write(root.join("Cargo.toml"), "[workspace]\n").expect("manifest");

    let trybuild_root = root.join("target/tests/trybuild");
    write_pristine_profile(&trybuild_root);
    let sibling = root.join("target/tests/generated-check");
    write_pristine_profile(&sibling);

    let tree = TrybuildTree::new(&crate_root, "under-test", "family", "variant")
        .vouching_for_sibling_target("generated-check");
    let inputs = tree
        .fingerprint_from(&crate_root, None)
        .expect("the fixture inputs");
    let mut preparation = nested_cargo::Preparation::for_fixture(
        nested_cargo::Sources::new("family", "variant", inputs),
        nested_cargo::Directories::new(trybuild_root.clone(), crate_root.clone()),
    )
    .expect("the preparation");
    preparation.artefacts = tree
        .artefact_directories(&trybuild_root)
        .expect("the artefact directories");
    assert!(
        preparation.artefacts.contains(&sibling),
        "the sibling target must be one of the recorded artefact directories"
    );

    nested_cargo::prepare_now(&preparation, || {
        Ok(nested_cargo::PreparationSummary::default())
    })
    .expect("the intact family should stamp");
    admit(&preparation).expect("the intact family must pass the gate");

    // Evict only the sibling target; the shared tree and its stamp survive.
    fs::remove_dir_all(&sibling).expect("evict the sibling target");
    let refused = admit(&preparation).expect_err("an evicted sibling target must refuse admission");
    assert_eq!(
        refused.kind(),
        std::io::ErrorKind::NotFound,
        "the refusal must be the gate's missing-preparation error: {refused}"
    );
    let message = refused.to_string();
    assert!(
        message.contains("generated-check"),
        "the refusal must name the evicted target: {message}"
    );

    // The unconditional preparation runs its closure again...
    let ran = Cell::new(false);
    nested_cargo::prepare_now(&preparation, || {
        ran.set(true);
        write_pristine_profile(&sibling);
        Ok(nested_cargo::PreparationSummary::default())
    })
    .expect("the preparation should re-warm the evicted sibling");
    assert!(
        ran.get(),
        "the preparation must run its closure after an eviction"
    );
    // ...and the family is admissible again.
    admit(&preparation).expect("the re-warmed family must pass the gate");
}
