//! The record key: repository inputs, Cargo configuration, and toolchain.
//!
//! Split from the fixture helpers because the key is composed once per
//! preparation and once per reader, from the stable scratch root rather than
//! any experiment's disposable tree. The walk covers both the workspace
//! ancestry and the scratch root's own ancestry so configuration beneath an
//! external target directory invalidates the record.

use std::{
    fs,
    io,
    path::{Path, PathBuf},
};

use rstest_bdd_harness::nested_cargo::{
    Deadline,
    Directories,
    Preparation,
    ProfileDestination,
    Sources,
    cargo_config_inputs_from,
    env_for_directory,
    input_hash,
    instruments_within,
};

use super::{INPUTS, build_settings};
use crate::record::compose_key;

/// The workspace root the repository inputs live under.
pub(crate) fn workspace_root() -> PathBuf {
    let lexical = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&lexical).unwrap_or(lexical)
}

/// The repository inputs that determine what the experiments compile.
///
/// Only named files and the fixture source directory are hashed, never the
/// scratch root itself: a custom `CARGO_TARGET_DIR` could otherwise place the
/// record or build output inside a hashed root, so publishing the record
/// would invalidate the key it was written under. Cargo configuration is
/// collected for the workspace ancestry and for the stable fixture scratch
/// ancestry, because a build beneath an external target tree reads
/// configuration along that tree's own path to the filesystem root.
pub(crate) fn harness_inputs() -> io::Result<Vec<PathBuf>> {
    let workspace = workspace_root();
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let mut roots: Vec<PathBuf> = [
        "Cargo.toml",
        "Cargo.lock",
        "crates/rstest-bdd-harness/Cargo.toml",
        "crates/rstest-bdd-harness/src",
        "crates/rstest-bdd-harness/tests/variant_admission.rs",
        "crates/rstest-bdd-harness/tests/variant_admission",
    ]
    .into_iter()
    .map(|entry| workspace.join(entry))
    .filter(|path| path.exists())
    .collect();
    let mut configs = cargo_config_inputs_from(&workspace, &workspace)?;
    configs.extend(cargo_config_inputs_from(&workspace, scratch)?);
    configs.sort();
    configs.dedup();
    roots.extend(configs);
    Ok(roots)
}

/// Compose the current record key, including the resolved toolchain identity.
///
/// The probe runs from the stable scratch root the fixture builds run beneath,
/// under the filtered environment, so a relative toolchain configuration or a
/// Cargo configuration on that ancestry resolves as the nested build does and
/// the preparation and every reader identify the same compiler; only
/// build-relevant variables enter the key. The probe is bounded by `deadline`.
pub(crate) fn describe_key(deadline: Deadline) -> io::Result<String> {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(scratch)?;
    let environment = env_for_directory(scratch, ProfileDestination::ChildScratch)?;
    let probe_preparation = probe_preparation(scratch, environment.clone())?;
    let instruments = instruments_within(&probe_preparation, deadline);
    let toolchain = (instruments.probe)()?;
    let inputs = input_hash(&harness_inputs()?)?;
    Ok(compose_key(
        &inputs,
        &toolchain,
        &build_settings(&environment),
    ))
}

/// The preparation description the toolchain probe runs under.
///
/// Its working directory is the fixture scratch root, where the nested builds
/// run, so a `rust-toolchain.toml` or Cargo configuration on that ancestry
/// resolves as the build does. Split out so the context can be asserted
/// without spawning a compiler.
pub(super) fn probe_preparation(
    scratch: &Path,
    environment: rstest_bdd_harness::nested_cargo::NestedCargoEnv,
) -> io::Result<Preparation> {
    Preparation::new(
        Sources::new("variant-admission-key", "key", INPUTS),
        Directories::new(scratch.to_path_buf(), scratch.to_path_buf()),
        environment,
    )
}
