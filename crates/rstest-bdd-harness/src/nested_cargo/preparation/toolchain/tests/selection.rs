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

use std::{fs, io, path::Path};

use rstest::rstest;

use super::super::toolchain_identity;
use crate::nested_cargo::{
    NestedCargoEnv,
    ProfileDestination,
    env_from_vars,
    preparation::test_shims::write_compiler,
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
    fn environment(self, root: &Path, compiler: &Path) -> io::Result<NestedCargoEnv> {
        let target = root.join("target");
        match self {
            Self::Rustc => env_from_vars(
                vec![("RUSTC".into(), compiler.as_os_str().to_os_string())],
                Some(&target),
                ProfileDestination::Caller,
            ),
            Self::CargoBuildRustc => env_from_vars(
                vec![(
                    "CARGO_BUILD_RUSTC".into(),
                    compiler.as_os_str().to_os_string(),
                )],
                Some(&target),
                ProfileDestination::Caller,
            ),
            Self::Configuration => {
                let cargo = root.join(".cargo");
                fs::create_dir_all(&cargo)?;
                fs::write(
                    cargo.join("config.toml"),
                    "[build]\nrustc = \"tools/rustc\"\n",
                )?;
                env_from_vars(vec![], Some(&target), ProfileDestination::Caller)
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
        vec![(
            "CARGO_BUILD_RUSTC".into(),
            selected.as_os_str().to_os_string(),
        )],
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
