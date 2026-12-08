//! Reading and selectively evicting the paths a preparation stamp recorded.
//!
//! The stamp's on-disk name and grammar are deliberately repeated here. They
//! are private to the crate, but they are the contract this regression reads:
//! the recorded paths are what the gate compares, so a change to either name or
//! grammar should make this test fail rather than silently stop testing it.
//!
//! Eviction is selective because `cargo clean -p` removes every feature variant
//! of the package. Removing only the paths carrying one variant's metadata hash
//! leaves the sibling's files in place, which is the state the old
//! hash-substitution rule wrongly admitted.

use std::{
    collections::BTreeSet,
    fs,
    io,
    path::{Path, PathBuf},
};

use rstest_bdd_harness::nested_cargo::Preparation;

/// The suffix Cargo's preparation stamp is written under.
const STAMP_SUFFIX: &str = ".rstest-bdd-prepared";

/// The stamp line prefix that names one recorded artefact.
const RECORDED_PREFIX: &str = "out\t";

/// The stamp file the preparation writes inside its stamped root.
fn stamp_path(preparation: &Preparation) -> PathBuf {
    preparation
        .directory
        .join(format!(".{}{STAMP_SUFFIX}", preparation.family))
}

/// The stamp file's bytes, so a sibling's preparation can be shown not to
/// rewrite them.
pub(super) fn stamp_bytes(preparation: &Preparation) -> io::Result<Vec<u8>> {
    fs::read(stamp_path(preparation))
}

/// The artefact paths a family's stamp recorded, in recorded order.
pub(super) fn recorded_paths(preparation: &Preparation) -> io::Result<Vec<String>> {
    let text = fs::read_to_string(stamp_path(preparation))?;
    Ok(text
        .lines()
        .filter_map(|line| line.strip_prefix(RECORDED_PREFIX))
        .map(str::to_owned)
        .collect())
}

/// The 16-hex metadata hashes named by a list of recorded paths.
///
/// A unit's hash appears in the directory Cargo filed it under, in the output
/// file name, or both, depending on Cargo's layout. The shared uplifted copy at
/// the profile root carries no hash, which is why the eviction below leaves it
/// alone.
pub(super) fn metadata_hashes(recorded: &[String]) -> BTreeSet<String> {
    let mut hashes = BTreeSet::new();
    for name in recorded {
        // The splitter yields only hexadecimal characters, so a sixteen-byte
        // token here is exactly Cargo's metadata hash.
        for token in name.split(|character: char| !character.is_ascii_hexdigit()) {
            if token.len() == 16 {
                hashes.insert(token.to_owned());
            }
        }
    }
    hashes
}

/// The unit directory a recorded path belongs to, when Cargo's layout gives it
/// one.
///
/// Cargo 1.100 files each unit under `build/<package>/<hash>/`, so one directory
/// holds its `out` outputs, its `.d` records and its `fingerprint` store.
/// Removing that directory is the selective eviction `cargo clean -p` cannot
/// perform once two feature variants share the package name.
fn unit_directory(profile: &Path, name: &str) -> Option<PathBuf> {
    let components: Vec<&str> = name.split('/').collect();
    let build = components.iter().position(|part| *part == "build")?;
    let prefix = components.get(..=build + 1)?;
    let unit = components.get(build + 2)?;
    let mut directory = profile.to_path_buf();
    for part in prefix {
        directory.push(part);
    }
    directory.push(unit);
    Some(directory)
}

/// The `.d` record's stem for an output file.
///
/// A library output is `lib<stem>.<extension>` and its record is `<stem>.d`; a
/// binary output is `<stem>` or `<stem>.<extension>` with the same record name.
fn dep_info_stem(file: &str) -> &str {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    stem.strip_prefix("lib").unwrap_or(stem)
}

/// Remove the files one family's stamp recorded, and the unit directories they
/// are filed in.
///
/// Only paths carrying a metadata hash are removed: the shared uplifted copy at
/// the profile root is not this variant's alone, and the other family's files
/// must survive. The classic `deps` layout also needs the output's `.d` record
/// removed so Cargo cannot treat the partially evicted unit as current.
pub(super) fn evict_recorded(profile: &Path, recorded: &[String]) -> io::Result<()> {
    let mut unit_dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for name in recorded {
        if metadata_hashes(std::slice::from_ref(name)).is_empty() {
            continue;
        }
        let path = profile.join(name);
        if path.is_file() {
            fs::remove_file(&path)?;
        }
        if let Some(directory) = unit_directory(profile, name) {
            unit_dirs.insert(directory);
        }
        let components: Vec<&str> = name.split('/').collect();
        if components
            .first()
            .is_some_and(|part| *part == ".fingerprint")
        {
            if let Some(unit) = components.get(1) {
                unit_dirs.insert(profile.join(".fingerprint").join(unit));
            }
        }
        if components.first().is_some_and(|part| *part == "deps") {
            if let Some(file) = components.last() {
                let stem = dep_info_stem(file);
                let dep = profile.join("deps").join(format!("{stem}.d"));
                if dep.is_file() {
                    fs::remove_file(dep)?;
                }
            }
        }
    }
    for directory in unit_dirs {
        if directory.exists() {
            fs::remove_dir_all(directory)?;
        }
    }
    Ok(())
}
