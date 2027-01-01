//! Fixture and Cargo-driving helpers for the variant-admission regression.
//!
//! The test binary keeps its cases in `variant_admission.rs`; this module
//! supplies the temporary crate, the bounded Cargo commands and the admission
//! queries they share. Splitting them keeps each file inside the repository's
//! line budget without hiding the behaviour under test.
//!
//! The fixture source is written only when an experiment starts. The assertion
//! cases locate the published record under Cargo's integration-test scratch
//! root without creating a fixture crate, so a reader never writes source or
//! grants Cargo a build. The record key lives in the `key` child module.

use std::{
    fs,
    io,
    path::{Path, PathBuf},
};

use rstest_bdd_harness::nested_cargo::{
    Admission,
    CapturedOutput,
    Deadline,
    Directories,
    Instruments,
    NestedCargoEnv,
    PREPARATION_COMMAND_TIMEOUT,
    Preparation,
    ProfileDestination,
    Sources,
    admit_with_probe,
    ensure_prepared_building_reported,
    env_for_directory,
};

use super::record::RECORD_FILE;

#[path = "support/cargo.rs"]
mod cargo;

pub(super) use cargo::{
    Invocation,
    cargo_within,
    clean_package_within,
    fixture_command,
    prepare_within,
    spawn_bound,
};

#[path = "support/key.rs"]
mod key;

pub(super) use key::describe_key;

/// The compiler identity both stamps are composed against.
///
/// Injected rather than probed so the fingerprint is a fixed input: the case is
/// about the artefact names Cargo leaves, not about identifying a toolchain.
pub(super) const IDENTITY: &str = "rustc 1.100.0 (variant-admission fixture)";

/// The fixture package built under two feature selections.
pub(super) const PACKAGE: &str = "variant-fixture";

/// The feature that makes the second variant a different request.
pub(super) const FEATURE: &str = "variant-b";

/// The caller-supplied input hash shared by both families.
pub(super) const INPUTS: &str = "inputs";

/// The fixture manifest: one package, one empty feature, and its own workspace.
const MANIFEST: &str = concat!(
    "[package]\n",
    "name = \"variant-fixture\"\n",
    "version = \"0.1.0\"\n",
    "edition = \"2021\"\n",
    "\n",
    "[workspace]\n",
    "\n",
    "[features]\n",
    "variant-b = []\n",
);

/// The fixture source: one function whose presence depends on the feature.
const SOURCE: &str = concat!(
    "//! Variant-admission fixture.\n",
    "\n",
    "/// The unconditional marker.\n",
    "pub fn marker() -> &'static str { \"a\" }\n",
    "\n",
    "/// The marker only the second feature selection compiles.\n",
    "#[cfg(feature = \"variant-b\")]\n",
    "pub fn marker_b() -> &'static str { \"b\" }\n",
);

/// A scratch fixture crate and the target directory its variants build into.
pub(super) struct Fixture {
    /// Owns the tree; dropping it removes the crate and both target profiles.
    _directory: tempfile::TempDir,
    /// The stamped root, which also holds each family's stamp file.
    root: PathBuf,
    /// The fixture crate's manifest directory.
    source: PathBuf,
    /// The nested builds' target directory.
    target: PathBuf,
}

impl Fixture {
    /// Write the fixture crate under Cargo's integration-test scratch root.
    ///
    /// The scratch root is inside the resolved target directory rather than
    /// the system temporary directory, so the builds land where this
    /// repository's tooling expects generated trees and are cleaned up with
    /// the test. The manifest declares `[workspace]` so the crate is its own
    /// workspace even though it sits beneath this repository's root.
    pub(super) fn new() -> io::Result<Self> {
        let scratch = scratch_root();
        fs::create_dir_all(&scratch)?;
        let directory = tempfile::Builder::new()
            .prefix("variant-admission-")
            .tempdir_in(&scratch)?;
        let root = directory.path().to_path_buf();
        let source = root.join("fixture");
        fs::create_dir_all(source.join("src"))?;
        fs::write(source.join("Cargo.toml"), MANIFEST)?;
        fs::write(source.join("src/lib.rs"), SOURCE)?;
        let target = root.join("target");
        Ok(Self {
            _directory: directory,
            root,
            source,
            target,
        })
    }

    /// Describe a family that builds this fixture into the shared profile.
    ///
    /// The nested Cargo commands run from the stable scratch root with an
    /// explicit `--manifest-path`, the same directory the record key resolves
    /// Cargo configuration and probes the compiler from. Cargo resolves a
    /// relative `CARGO_HOME` against the command's directory and discovers
    /// configuration by walking up from it, so running the fixture two
    /// directories deeper would let a relative home or a scratch-root
    /// configuration change the build without changing the key.
    pub(super) fn preparation(&self, family: &str, variant: &str) -> io::Result<Preparation> {
        let environment = env_for_directory(&self.target, ProfileDestination::ChildScratch)?;
        let mut preparation = Preparation::new(
            Sources::new(family, variant, INPUTS),
            Directories::new(self.root.clone(), scratch_root()),
            environment,
        )?;
        preparation.owned_packages = vec![PACKAGE.to_owned()];
        Ok(preparation)
    }

    /// The manifest path the family's nested Cargo commands build.
    ///
    /// Passed through [`fixture_command`] so every command names the fixture
    /// crate even though its working directory is the scratch root the key
    /// resolves configuration and probes the compiler from.
    pub(super) fn manifest_path(&self) -> String {
        self.source.join("Cargo.toml").display().to_string()
    }
}

/// Cargo's integration-test scratch root.
///
/// The fixture Cargo commands run here and the record key resolves its Cargo
/// configuration and compiler probe here, so the two halves of a preparation
/// cannot disagree about a relative `CARGO_HOME` or the configuration walk
/// that starts at the command's directory.
pub(super) fn scratch_root() -> PathBuf { PathBuf::from(env!("CARGO_TARGET_TMPDIR")) }

/// The published record's stable path below Cargo's integration-test scratch root.
///
/// The experiments' crate directories are disposable and disappear when their
/// `TempDir` drops, so the record cannot live beside their stamps. Cargo's
/// scratch root is stable for the target directory the binary was built in,
/// including an isolated validation target root, and is removed with that tree.
pub(super) fn record_path() -> PathBuf { scratch_root().join(RECORD_FILE) }

/// A fresh deadline for a reader's toolchain probe.
pub(super) fn reader_deadline() -> Deadline { Deadline::starting_now(PREPARATION_COMMAND_TIMEOUT) }

/// The command-local variable that activates the preparation hook.
///
/// `make prepare-nested-fixtures` and the coverage `prepare-command`s set it
/// as a command-local assignment, so it never enters the environment of a
/// timed consumer and, because it is not a build setting, never enters the
/// record key.
pub(super) const PREPARATION_MARKER: &str = "RSTEST_BDD_VARIANT_ADMISSION_PREPARE";

/// Whether `value` is the exact value that activates preparation.
fn is_activation_value(value: Option<&std::ffi::OsStr>) -> bool {
    value.and_then(|value| value.to_str()) == Some("1")
}

/// Whether this process was started by the explicit preparation pass.
pub(super) fn is_preparation_activated() -> bool {
    is_activation_value(std::env::var_os(PREPARATION_MARKER).as_deref())
}

/// The shared deadline for the two preparation experiments.
///
/// Three preparation command caps: 25 m × 3 = 75 m, under the default
/// preparation period of 80 m with five minutes left for reporting.
pub(super) fn experiment_window() -> Deadline {
    Deadline::starting_now(PREPARATION_COMMAND_TIMEOUT.saturating_mul(3))
}

/// Ask whether the family may reuse its tree without preparing it.
pub(super) fn admission(preparation: &Preparation) -> io::Result<Admission> {
    admit_with_probe(preparation, true, || Ok(IDENTITY.to_owned()))
}

/// Require the Nextest gate to refuse without invoking its build callback.
///
/// Returns the refusal error and whether the callback ran. The callback's own
/// returned error must never be mistaken for the refusal, so it is recorded
/// separately.
pub(super) fn nextest_refusal(preparation: &Preparation) -> io::Result<(io::Error, bool)> {
    let mut callback_invoked = false;
    let outcome = ensure_prepared_building_reported(
        preparation,
        true,
        Instruments::new(|| Ok(IDENTITY.to_owned()), |_: &str| {}),
        || {
            callback_invoked = true;
            Err(io::Error::other("a timed test must never prepare"))
        },
    );
    match outcome {
        Ok(outcome) => Err(io::Error::other(format!(
            "the gate must refuse an evicted stamp, got {outcome:?}"
        ))),
        Err(error) => Ok((error, callback_invoked)),
    }
}

/// Exact build-relevant settings that enter the record key.
const BUILD_SETTING_EXACT: [&str; 5] = [
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_INCREMENTAL",
    "RUSTDOCFLAGS",
    "RUSTUP_TOOLCHAIN",
];

/// Prefixes of the build-relevant settings that enter the record key.
const BUILD_SETTING_PREFIXES: [&str; 5] = [
    "RUSTC",
    "RUSTDOC",
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
];

/// The build-relevant environment settings that enter the record key.
///
/// The same set the preparation stamp fingerprints; everything else is
/// runner-only or temporary and must not make a current record stale.
/// `CARGO_TARGET_DIR` and `CARGO_TARGET_TMPDIR` are excluded because they name
/// scratch paths that differ between runners and validation target roots; the
/// fixture preparation sets its own target directory anyway.
pub(super) fn build_settings(environment: &NestedCargoEnv) -> Vec<(String, String)> {
    let mut settings: Vec<(String, String)> = environment
        .iter()
        .filter_map(|(key, value)| {
            let name = key.to_string_lossy().into_owned();
            is_build_setting(&name).then(|| {
                let value = value
                    .to_str()
                    .map_or_else(|| value.to_string_lossy().into_owned(), str::to_owned);
                (name, value)
            })
        })
        .collect();
    settings.sort();
    settings
}

/// Whether `name` is a build-relevant setting for the record key.
fn is_build_setting(name: &str) -> bool {
    // Both name scratch paths that differ between runners and validation target
    // roots; the fixture preparation sets its own target directory anyway.
    let is_scratch_path = name == "CARGO_TARGET_DIR" || name == "CARGO_TARGET_TMPDIR";
    !is_scratch_path
        && (BUILD_SETTING_EXACT.contains(&name)
            || BUILD_SETTING_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix)))
}

#[cfg(test)]
#[path = "support_tests.rs"]
mod tests;
