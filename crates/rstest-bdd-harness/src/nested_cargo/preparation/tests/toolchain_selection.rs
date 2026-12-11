//! The stamp gate's view of compiler selection.
//!
//! The toolchain cases assert the recorded identity; these assert the decision
//! that identity exists to drive. A family is prepared, the compiler the build
//! would run is replaced in place without changing its path or any recorded
//! selector, and the gate must refuse the stamp the preparation just wrote.
//! Checking only the resolved path or the configuration text would miss the
//! defect, because neither changes here.
//!
//! The shims are shell scripts, so the cases are Unix-only.

#![cfg(unix)]

use std::{fs, io, path::Path};

use rstest::rstest;

use super::{populate_profile, preparation};
use crate::nested_cargo::{
    Preparation,
    PreparationOutcome,
    PreparationSummary,
    ProfileDestination,
    ensure_prepared_building,
    env_from_vars,
    preparation::test_shims::write_compiler,
    prepare_now,
};

/// A selector whose value stays the same while the compiler at its path changes.
#[derive(Clone, Copy)]
enum Selector {
    /// The environment form of `build.rustc`.
    CargoBuildRustc,
    /// A `build.rustc` value in the family's own configuration.
    Configuration,
}

impl Selector {
    /// A prepared family rooted at `root`, selecting `compiler` this way.
    fn family(self, root: &Path, compiler: &Path) -> io::Result<Preparation> {
        let target = root.join("target");
        populate_profile(&target)?;
        let environment = match self {
            Self::CargoBuildRustc => env_from_vars(
                vec![(
                    "CARGO_BUILD_RUSTC".into(),
                    compiler.as_os_str().to_os_string(),
                )],
                Some(&target),
                ProfileDestination::Caller,
            )?,
            Self::Configuration => {
                let cargo = root.join(".cargo");
                fs::create_dir_all(&cargo)?;
                fs::write(
                    cargo.join("config.toml"),
                    "[build]\nrustc = \"tools/rustc\"\n",
                )?;
                env_from_vars(vec![], Some(&target), ProfileDestination::Caller)?
            }
        };
        preparation(root, &environment, "v", "hash")
    }
}

#[rstest]
#[case::cargo_build_rustc(Selector::CargoBuildRustc)]
#[case::configuration(Selector::Configuration)]
fn a_compiler_replaced_in_place_refuses_the_stamp(#[case] selector: Selector) -> io::Result<()> {
    // The selector's value and the compiler's path are identical before and
    // after the replacement, so only the probed identity can distinguish the
    // two toolchains. Without it the stamp stays valid and the timed assertion
    // recompiles the dependency graph inside its own deadline — the failure the
    // preparation stamp exists to prevent.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = root.join("tools/rustc");
    write_compiler(&compiler, "one")?;
    let family = selector.family(&root, &compiler)?;

    // The closure stands in for the build. The profile is already populated, so
    // the gate's artefact checks describe a tree it can vouch for.
    prepare_now(&family, || Ok(PreparationSummary::default()))?;
    assert_eq!(
        ensure_prepared_building(&family, true, || panic!("a fresh stamp must be reused"))?,
        PreparationOutcome::Reused,
        "the control must show the stamp accepted before the replacement"
    );

    write_compiler(&compiler, "two")?;
    let error =
        ensure_prepared_building(&family, true, || panic!("a timed test must never prepare"))
            .expect_err("a compiler replaced at the same path must invalidate the stamp");

    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "under nextest a stale stamp is a fail-fast refusal: {error}"
    );
    let text = error.to_string();
    assert!(
        text.contains(&family.family) && text.contains("missing or stale"),
        "the refusal must name the family and the stale stamp: {text}"
    );
    Ok(())
}
