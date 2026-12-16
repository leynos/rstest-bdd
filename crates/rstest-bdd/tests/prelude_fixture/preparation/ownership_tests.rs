//! Regression tests for the prelude family's artefact ownership.
//!
//! The prelude fixtures build into the workspace profile that the rebuild
//! experiment also stamps and then evicts by design with
//! `cargo clean -p <fixture>`. A family that claims the whole profile vouches
//! for those sibling units and its stamp is refused for ever once they are
//! cleaned. These cases pin the two halves of the claim: a sibling's units are
//! ignored, and the family's own units still invalidate the stamp.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use cap_std::ambient_authority;
use rstest_bdd_harness::nested_cargo::{
    self,
    Directories,
    Preparation,
    PreparationSummary,
    ProfileDestination,
    Sources,
};

use super::describe;

/// A package the rebuild experiment builds and cleans; the prelude never owns it.
const SIBLING_PACKAGE: &str = "rstest-bdd-rebuild-invalidation-fixture";

/// A registry package the fixtures resolve, so the family owns it if built.
const OWNED_REGISTRY_PACKAGE: &str = "inventory";

/// Build a prelude-family preparation over a temporary target directory.
fn prepared_family() -> io::Result<(tempfile::TempDir, Preparation)> {
    let described = describe()?;
    let external = tempfile::tempdir()?;
    let env = nested_cargo::env_from_vars(
        vec![
            (
                OsString::from("CARGO_TARGET_DIR"),
                external.path().as_os_str().to_os_string(),
            ),
            (
                OsString::from("CARGO_HOME"),
                external.path().join("cargo-home").into_os_string(),
            ),
        ],
        Some(external.path()),
        ProfileDestination::Caller,
    )?;
    let root = external.path().join("tests/prelude-fixture");
    let mut preparation = Preparation::new(
        Sources::new(
            described.family.clone(),
            described.variant.clone(),
            described.inputs.clone(),
        ),
        Directories::new(&root, external.path()),
        env,
    )?;
    preparation.owned_packages = described.owned_packages.clone();
    preparation.owned_if_built = described.owned_if_built.clone();

    let target = target_directory(&preparation)?;
    let mut packages: Vec<&str> = preparation
        .owned_packages
        .iter()
        .map(String::as_str)
        .collect();
    packages.push(OWNED_REGISTRY_PACKAGE);
    packages.push(SIBLING_PACKAGE);
    write_units(&target, &packages)?;
    nested_cargo::prepare_now(&preparation, || Ok(PreparationSummary::default()))?;
    gate(&preparation)?;
    Ok((external, preparation))
}

/// The target directory a preparation's environment resolves.
fn target_directory(preparation: &Preparation) -> io::Result<PathBuf> {
    preparation
        .environment
        .target_directory()?
        .ok_or_else(|| io::Error::other("a prepared family must resolve a target directory"))
}

/// Write one compiled unit and its fingerprint records per package.
fn write_units(target: &Path, packages: &[&str]) -> io::Result<()> {
    let deps = format!("{}/deps", nested_cargo::DEFAULT_PROFILE);
    let fingerprints = format!("{}/.fingerprint", nested_cargo::DEFAULT_PROFILE);
    let root = cap_std::fs::Dir::open_ambient_dir(target, ambient_authority())?;
    root.create_dir_all(&deps)?;
    root.create_dir_all(&fingerprints)?;
    for package in packages {
        let stem = format!("{package}-0123456789abcdef");
        root.write(format!("{deps}/{stem}.d"), b"dep-info")?;
        root.write(format!("{deps}/lib{stem}.rlib"), b"artefact")?;
        root.create_dir_all(format!("{fingerprints}/{stem}"))?;
        root.write(
            format!("{fingerprints}/{stem}/record"),
            b"fingerprint record",
        )?;
    }
    Ok(())
}

/// Evict one package's compiled units and fingerprint records.
fn evict_package(target: &Path, package: &str) -> io::Result<()> {
    let root = cap_std::fs::Dir::open_ambient_dir(target, ambient_authority())?;
    let prefix = format!("{package}-");
    evict_entries(
        &root,
        &format!("{}/deps", nested_cargo::DEFAULT_PROFILE),
        &prefix,
        cap_std::fs::Dir::remove_file,
    )?;
    evict_entries(
        &root,
        &format!("{}/.fingerprint", nested_cargo::DEFAULT_PROFILE),
        &prefix,
        cap_std::fs::Dir::remove_dir_all,
    )
}

/// Remove every entry in `directory` whose name starts with `prefix`.
///
/// `remove` distinguishes a file from a directory: the dep-info records are
/// files, while each fingerprint record is a directory.
fn evict_entries(
    root: &cap_std::fs::Dir,
    directory: &str,
    prefix: &str,
    remove: impl Fn(&cap_std::fs::Dir, String) -> io::Result<()>,
) -> io::Result<()> {
    for entry in root.read_dir(directory)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.starts_with(prefix) {
            remove(root, format!("{directory}/{name}"))?;
        }
    }
    Ok(())
}

/// Ask the gate whether the preparation is still valid.
fn gate(preparation: &Preparation) -> io::Result<()> {
    nested_cargo::ensure_prepared_building(preparation, true, || {
        panic!("this test never lets the gate prepare")
    })
    .map(|_outcome| ())
}

#[test]
fn a_siblings_units_do_not_invalidate_the_prelude_claim() -> io::Result<()> {
    let (_external, preparation) = prepared_family()?;
    let target = target_directory(&preparation)?;

    evict_package(&target, SIBLING_PACKAGE)?;
    if let Err(error) = gate(&preparation) {
        panic!("evicting a sibling family's units must not invalidate the prelude claim: {error}");
    }
    Ok(())
}

#[test]
fn evicting_an_owned_unit_invalidates_the_prelude_claim() -> io::Result<()> {
    let (_external, preparation) = prepared_family()?;
    let target = target_directory(&preparation)?;

    evict_package(&target, OWNED_REGISTRY_PACKAGE)?;
    match gate(&preparation) {
        Ok(()) => panic!("evicting an owned unit must invalidate the prelude claim"),
        Err(error) => assert_eq!(
            error.kind(),
            io::ErrorKind::NotFound,
            "an evicted owned unit must be reported as missing"
        ),
    }
    Ok(())
}
