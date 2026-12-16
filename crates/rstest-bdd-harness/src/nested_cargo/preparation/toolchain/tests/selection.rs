//! The three compiler selectors, observed through the real probe.
//!
//! Each case writes a compiler shim at one path, records the identity, replaces
//! the shim in place, and records the identity again. That is the failure the
//! second probe exists for: every selector leaves the *path* unchanged, so only
//! a probe that applies Cargo's own selection can notice the compiler changed.
//! The identity is the observable rather than the resolved path, because a
//! resolver that selected correctly but then probed the sibling compiler would
//! pass a path assertion and still record the wrong toolchain.
//!
//! The shims are shell scripts, so the cases are Unix-only.

use std::{ffi::OsString, fs, io, path::Path};

use rstest::rstest;

use super::super::toolchain_identity;
use crate::nested_cargo::{
    NestedCargoEnv,
    ProfileDestination,
    env_from_vars,
    preparation::test_shims::{write_compiler, write_script},
};

/// One of the three ways Cargo selects a compiler.
#[derive(Clone, Copy)]
enum Selector {
    /// The direct `RUSTC` environment variable.
    Rustc,
    /// The environment form of `build.rustc`.
    CargoBuildRustc,
    /// `build.rustc` in a `.cargo/config.toml`.
    Configuration,
}

impl Selector {
    /// The filtered environment selecting `compiler` this way.
    ///
    /// The configuration case leaves the environment free of selectors and
    /// writes a *relative* `build.rustc`, so it also pins that a configuration
    /// value is anchored to the configuration's own directory rather than to
    /// the directory the probe happens to start in.
    ///
    /// An isolated `CARGO_HOME` below `root` keeps the host's real Cargo
    /// configuration out of every case; the resolver refuses an environment
    /// that names no home at all.
    fn environment(self, root: &Path, compiler: &Path) -> io::Result<NestedCargoEnv> {
        let target = root.join("target");
        let with_home = |mut vars: Vec<(OsString, OsString)>| {
            vars.push((
                "CARGO_HOME".into(),
                root.join("cargo-home").into_os_string(),
            ));
            env_from_vars(vars, Some(&target), ProfileDestination::Caller)
        };
        match self {
            Self::Rustc => with_home(vec![("RUSTC".into(), compiler.as_os_str().to_os_string())]),
            Self::CargoBuildRustc => with_home(vec![(
                "CARGO_BUILD_RUSTC".into(),
                compiler.as_os_str().to_os_string(),
            )]),
            Self::Configuration => {
                let cargo = root.join(".cargo");
                fs::create_dir_all(&cargo)?;
                fs::write(
                    cargo.join("config.toml"),
                    "[build]\nrustc = \"tools/rustc\"\n",
                )?;
                with_home(Vec::new())
            }
        }
    }
}

#[rstest]
#[case::rustc(Selector::Rustc)]
#[case::cargo_build_rustc(Selector::CargoBuildRustc)]
#[case::configuration(Selector::Configuration)]
fn a_compiler_replaced_in_place_changes_the_recorded_identity(
    #[case] selector: Selector,
) -> io::Result<()> {
    // A stamp is sound only while the compiler it names still produces the
    // prepared artefacts. `cargo -vV` cannot see an in-place replacement, and
    // neither can the environment value or the configuration text, which are
    // identical before and after. The compiler's own `-vV` is the only field
    // that moves, and it must move for all three selectors.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = root.join("tools/rustc");
    write_compiler(&compiler, "one")?;
    let environment = selector.environment(&root, &compiler)?;

    let before = toolchain_identity(&environment, &root)?;
    write_compiler(&compiler, "two")?;
    let after = toolchain_identity(&environment, &root)?;

    assert!(
        before.contains("release: one"),
        "the first probe must identify the first compiler: {before}"
    );
    assert!(
        after.contains("release: two"),
        "the second probe must identify the replacement: {after}"
    );
    assert_ne!(
        before, after,
        "a compiler replaced at the same path must change the recorded identity"
    );
    Ok(())
}

/// The identity of `compiler` probed under an isolated Cargo home.
///
/// The target directory is synthetic: the probe never builds, but
/// [`env_from_vars`] needs an absolute one.
fn toolchain_environment(root: &Path, compiler: &Path) -> io::Result<NestedCargoEnv> {
    env_from_vars(
        vec![
            ("RUSTC".into(), compiler.as_os_str().to_os_string()),
            (
                "CARGO_HOME".into(),
                root.join("cargo-home").into_os_string(),
            ),
        ],
        Some(&root.join("target")),
        ProfileDestination::Caller,
    )
}

/// The identities before and after replacing the shim at `root/rustc`.
fn replacement_identities(root: &Path, first: &str, second: &str) -> io::Result<(String, String)> {
    let compiler = root.join("rustc");
    write_script(&compiler, first)?;
    let environment = toolchain_environment(root, &compiler)?;
    let before = toolchain_identity(&environment, root)?;
    write_script(&compiler, second)?;
    let after = toolchain_identity(&environment, root)?;
    Ok((before, after))
}

/// One verbose detail a same-path replacement can change.
#[derive(Clone, Copy)]
enum VerboseDetail {
    /// The LLVM version line.
    Llvm,
    /// The trailing output.
    TrailingOutput,
}

impl VerboseDetail {
    /// The shim scripts before and after the replacement.
    fn scripts(self) -> (&'static str, &'static str) {
        match self {
            Self::Llvm => (
                "printf 'release: same\\ncommit-hash: same\\nhost: host\\nLLVM version: 18\\n'",
                "printf 'release: same\\ncommit-hash: same\\nhost: host\\nLLVM version: 19\\n'",
            ),
            Self::TrailingOutput => (
                "printf 'release: same\\ncommit-hash: same\\nhost: host\\n'",
                "printf 'release: same\\ncommit-hash: same\\nhost: host\\n\\n'",
            ),
        }
    }

    /// The fragment only the first, and only the second, identity carries.
    fn fragments(self) -> (&'static str, &'static str) {
        match self {
            Self::Llvm => ("LLVM version: 18", "LLVM version: 19"),
            Self::TrailingOutput => ("host: host\n", "host: host\n\n"),
        }
    }
}

#[rstest]
#[case::llvm(VerboseDetail::Llvm)]
#[case::trailing_output(VerboseDetail::TrailingOutput)]
fn a_replacement_changing_one_verbose_detail_changes_the_identity(
    #[case] detail: VerboseDetail,
) -> io::Result<()> {
    // Cargo hashes the complete `rustc -vV` output. A replacement that keeps
    // release, commit-hash and host but changes another reported line — an
    // LLVM version or trailing output — must change the recorded identity, or
    // the stamp would survive a rebuild Cargo performs.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let (first, second) = detail.scripts();
    let (first_fragment, second_fragment) = detail.fragments();

    let (before, after) = replacement_identities(&root, first, second)?;

    assert!(
        before.contains(first_fragment),
        "the first probe must record the first output: {before:?}"
    );
    assert!(
        after.contains(second_fragment),
        "the second probe must record the replacement's output: {after:?}"
    );
    assert!(
        !before.contains(second_fragment),
        "the first output must not already contain the replacement's fragment: {before:?}"
    );
    assert_ne!(
        before, after,
        "a replacement that changes only one verbose detail must change the identity"
    );
    Ok(())
}

#[test]
fn rustc_beats_cargo_build_rustc_in_the_probe() -> io::Result<()> {
    // Cargo's precedence between the two environment forms. Probing the wrong
    // one would record an identity the build never runs, and an in-place
    // replacement at the winning path would then go unnoticed.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let direct = root.join("direct-rustc");
    let build = root.join("build-rustc");
    write_compiler(&direct, "direct")?;
    write_compiler(&build, "build")?;
    let environment = env_from_vars(
        vec![
            ("RUSTC".into(), direct.as_os_str().to_os_string()),
            ("CARGO_BUILD_RUSTC".into(), build.as_os_str().to_os_string()),
            (
                "CARGO_HOME".into(),
                root.join("cargo-home").into_os_string(),
            ),
        ],
        Some(&root.join("target")),
        ProfileDestination::Caller,
    )?;

    let identity = toolchain_identity(&environment, &root)?;
    assert!(
        identity.contains("release: direct"),
        "RUSTC must be the compiler identified: {identity}"
    );
    assert!(
        !identity.contains("release: build"),
        "CARGO_BUILD_RUSTC must not win over RUSTC: {identity}"
    );
    Ok(())
}

#[test]
fn cargo_build_rustc_beats_a_configuration_file_in_the_probe() -> io::Result<()> {
    // The environment form of `build.rustc` wins over the file form. Reading
    // the file first would identify a compiler the build never runs whenever a
    // developer or CI overrides one with `CARGO_BUILD_RUSTC`.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let selected = root.join("env-rustc");
    let configured = root.join("config-rustc");
    write_compiler(&selected, "env")?;
    write_compiler(&configured, "config")?;
    let cargo = root.join(".cargo");
    fs::create_dir_all(&cargo)?;
    fs::write(
        cargo.join("config.toml"),
        "[build]\nrustc = \"config-rustc\"\n",
    )?;
    let environment = env_from_vars(
        vec![
            (
                "CARGO_BUILD_RUSTC".into(),
                selected.as_os_str().to_os_string(),
            ),
            (
                "CARGO_HOME".into(),
                root.join("cargo-home").into_os_string(),
            ),
        ],
        Some(&root.join("target")),
        ProfileDestination::Caller,
    )?;

    let identity = toolchain_identity(&environment, &root)?;
    assert!(
        identity.contains("release: env"),
        "CARGO_BUILD_RUSTC must be the compiler identified: {identity}"
    );
    assert!(
        !identity.contains("release: config"),
        "a configuration file must not win over CARGO_BUILD_RUSTC: {identity}"
    );
    Ok(())
}
