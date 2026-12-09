//! Fixture and Cargo-driving helpers for the variant-admission regression.
//!
//! The test binary keeps its cases in `variant_admission.rs`; this module
//! supplies the temporary crate, the bounded Cargo commands and the admission
//! queries they share. Splitting them keeps each file inside the repository's
//! line budget without hiding the behaviour under test.

use std::{
    fs,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use rstest_bdd_harness::nested_cargo::{
    Admission,
    CapturedOutput,
    Directories,
    Instruments,
    Preparation,
    PreparationSummary,
    ProfileDestination,
    Sources,
    admit_with_probe,
    cargo_command,
    count_compiling,
    ensure_prepared_building_reported,
    env_for_directory,
    prepare_now_reported,
    run_bounded_with_timeout,
};

/// The compiler identity both stamps are composed against.
///
/// Injected rather than probed so the fingerprint is a fixed input: the case is
/// about the artefact names Cargo leaves, not about identifying a toolchain.
const IDENTITY: &str = "rustc 1.100.0 (variant-admission fixture)";

/// The fixture package built under two feature selections.
const PACKAGE: &str = "variant-fixture";

/// The feature that makes the second variant a different request.
pub(super) const FEATURE: &str = "variant-b";

/// The caller-supplied input hash shared by both families.
const INPUTS: &str = "inputs";

/// Wall-clock bound for one nested fixture build.
///
/// A development host's shared compile-admission queue can hold a cold unit
/// for many minutes; the shared 300 s default is a hang detector for a
/// prepared workspace, not a budget for a build that still has to wait for a
/// slot. This bound is a hang detector sized for that queue, not a target.
const NESTED_BUILD_TIMEOUT: Duration = Duration::from_secs(30 * 60);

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
        let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(scratch)?;
        let directory = tempfile::Builder::new()
            .prefix("variant-admission-")
            .tempdir_in(scratch)?;
        let root = directory.path().to_path_buf();
        let source = root.join("fixture");
        fs::create_dir_all(source.join("src"))?;
        fs::write(source.join("Cargo.toml"), manifest())?;
        fs::write(source.join("src/lib.rs"), source_text())?;
        let target = root.join("target");
        Ok(Self {
            _directory: directory,
            root,
            source,
            target,
        })
    }

    /// Describe a family that builds this fixture into the shared profile.
    pub(super) fn preparation(&self, family: &str, variant: &str) -> io::Result<Preparation> {
        let environment = env_for_directory(&self.target, ProfileDestination::ChildScratch)?;
        let mut preparation = Preparation::new(
            Sources::new(family, variant, INPUTS),
            Directories::new(self.root.clone(), self.source.clone()),
            environment,
        )?;
        preparation.owned_packages = vec![PACKAGE.to_owned()];
        Ok(preparation)
    }
}

/// The fixture manifest: one package, one empty feature, and its own workspace.
fn manifest() -> &'static str {
    concat!(
        "[package]\n",
        "name = \"variant-fixture\"\n",
        "version = \"0.1.0\"\n",
        "edition = \"2021\"\n",
        "\n",
        "[workspace]\n",
        "\n",
        "[features]\n",
        "variant-b = []\n",
    )
}

/// The fixture source: one function whose presence depends on the feature.
fn source_text() -> &'static str {
    concat!(
        "//! Variant-admission fixture.\n",
        "\n",
        "/// The unconditional marker.\n",
        "pub fn marker() -> &'static str { \"a\" }\n",
        "\n",
        "/// The marker only the second feature selection compiles.\n",
        "#[cfg(feature = \"variant-b\")]\n",
        "pub fn marker_b() -> &'static str { \"b\" }\n",
    )
}

/// Run one bounded `cargo` command with the preparation's environment.
pub(super) fn cargo(preparation: &Preparation, args: &[&str]) -> io::Result<CapturedOutput> {
    let mut command = cargo_command(&preparation.environment, &preparation.working_directory);
    command.args(args);
    let captured = CapturedOutput::from(run_bounded_with_timeout(
        &mut command,
        NESTED_BUILD_TIMEOUT,
    )?);
    if captured.status {
        return Ok(captured);
    }
    Err(io::Error::other(format!(
        "cargo {} failed:\n{captured}",
        args.join(" ")
    )))
}

/// Prepare `preparation`, building `features` when it names one.
pub(super) fn prepare(preparation: &Preparation, features: Option<&str>) -> io::Result<()> {
    let features = features.map(str::to_owned);
    prepare_now_reported(
        preparation,
        Instruments::new(|| Ok(IDENTITY.to_owned()), |_: &str| {}),
        || {
            let mut args = vec!["build", "--offline"];
            if let Some(feature) = features.as_deref() {
                args.extend(["--features", feature]);
            }
            let output = cargo(preparation, &args)?;
            Ok(PreparationSummary {
                compiled_units: count_compiling(output.stderr.as_bytes()),
            })
        },
    )
}

/// Evict every variant of the package, as the rebuild experiment does.
pub(super) fn clean_package(preparation: &Preparation) -> io::Result<()> {
    cargo(preparation, &["clean", "--offline", "-p", PACKAGE]).map(|_| ())
}

/// Ask whether the family may reuse its tree without preparing it.
pub(super) fn admission(preparation: &Preparation) -> io::Result<Admission> {
    admit_with_probe(preparation, true, || Ok(IDENTITY.to_owned()))
}

/// Require the Nextest gate to refuse without invoking its build callback.
pub(super) fn nextest_refusal(preparation: &Preparation) -> io::Result<io::Error> {
    let outcome = ensure_prepared_building_reported(
        preparation,
        true,
        Instruments::new(|| Ok(IDENTITY.to_owned()), |_: &str| {}),
        || panic!("a timed test must never prepare"),
    );
    match outcome {
        Ok(outcome) => panic!("the gate must refuse an evicted stamp, got {outcome:?}"),
        Err(error) => Ok(error),
    }
}
