//! The stamp gate's view of compiler selection.
//!
//! The toolchain cases assert the recorded identity; these assert the decision
//! that identity exists to drive. A family is prepared, the compiler the build
//! would run is replaced in place without changing its path or any recorded
//! selector, and both the build-capable gate and the read-only admission query
//! must refuse the stamp the preparation just wrote. Checking only the resolved
//! path or the configuration text would miss the defect, because neither
//! changes here.
//!
//! Each case names all three selectors and an isolated `CARGO_HOME`, so the
//! host's configuration cannot decide what is probed and every selection route
//! reaches the same real shim. The shims are shell scripts, so the cases are
//! Unix-only.

#![cfg(unix)]

use std::{ffi::OsString, fs, io, path::Path};

use rstest::rstest;

use super::{populate_profile, preparation};
use crate::nested_cargo::{
    Admission,
    Preparation,
    PreparationOutcome,
    PreparationSummary,
    ProfileDestination,
    admit,
    ensure_prepared_building,
    env_from_vars,
    preparation::test_shims::{write_compiler, write_env_compiler},
    prepare_now,
};

/// One of the three ways Cargo selects a compiler.
#[derive(Clone, Copy)]
enum Selector {
    /// The direct `RUSTC` environment variable.
    Rustc,
    /// The environment form of `build.rustc`.
    CargoBuildRustc,
    /// A `build.rustc` value in the family's own configuration.
    Configuration,
}

impl Selector {
    /// A prepared family rooted at `root`, selecting `compiler` this way.
    ///
    /// `CARGO_HOME` points below `root`, so the host's Cargo configuration is
    /// outside the walk and the resolver never needs the process's home.
    fn family(self, root: &Path, compiler: &Path) -> io::Result<Preparation> {
        let target = root.join("target");
        populate_profile(&target)?;
        let with_home = |mut vars: Vec<(OsString, OsString)>| {
            vars.push((
                "CARGO_HOME".into(),
                root.join("cargo-home").into_os_string(),
            ));
            env_from_vars(vars, Some(&target), ProfileDestination::Caller)
        };
        let environment = match self {
            Self::Rustc => with_home(vec![("RUSTC".into(), compiler.as_os_str().to_os_string())])?,
            Self::CargoBuildRustc => with_home(vec![(
                "CARGO_BUILD_RUSTC".into(),
                compiler.as_os_str().to_os_string(),
            )])?,
            Self::Configuration => {
                let cargo = root.join(".cargo");
                fs::create_dir_all(&cargo)?;
                fs::write(
                    cargo.join("config.toml"),
                    "[build]\nrustc = \"tools/rustc\"\n",
                )?;
                with_home(Vec::new())?
            }
        };
        preparation(root, &environment, "v", "hash")
    }
}

#[rstest]
#[case::rustc(Selector::Rustc)]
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
        admit(&family, true)?,
        Admission::Reusable,
        "the read-only query must accept the fresh stamp"
    );
    assert_eq!(
        ensure_prepared_building(&family, true, || panic!("a fresh stamp must be reused"))?,
        PreparationOutcome::Reused,
        "the control must show the stamp accepted before the replacement"
    );

    write_compiler(&compiler, "two")?;
    assert_eq!(
        admit(&family, true)?,
        Admission::NotPrepared,
        "the read-only query must see the stamp invalidated by the replacement"
    );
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

/// Point the family's configuration at the shim and set its probe value.
fn write_probe_config(root: &Path, value: &str) -> io::Result<()> {
    let cargo = root.join(".cargo");
    fs::create_dir_all(&cargo)?;
    fs::write(
        cargo.join("config.toml"),
        format!("[build]\nrustc = \"tools/rustc\"\n[env]\nRSTEST_BDD_PROBE = \"{value}\"\n"),
    )
}

/// Set only the nearer `[env]` value; the ancestor supplies `force`.
fn write_near_probe_config(root: &Path, value: &str) -> io::Result<()> {
    let cargo = root.join(".cargo");
    fs::create_dir_all(&cargo)?;
    fs::write(
        cargo.join("config.toml"),
        format!("[env]\nRSTEST_BDD_PROBE = {{ value = \"{value}\" }}\n"),
    )
}

#[test]
fn an_option_field_merged_from_an_ancestor_refuses_the_stamp() -> io::Result<()> {
    // Cargo merges the `[env]` tables recursively, so the ancestor's
    // `force = true` applies to the nearer file's value and overrides the
    // child's `RSTEST_BDD_PROBE`. If the probe took the nearer whole entry, the
    // child's value would win, both identities would read the same, and
    // changing the nearer value would leave the stamp reusable.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let target = root.join("target");
    populate_profile(&target)?;
    let compiler = root.join("tools/rustc");
    write_env_compiler(&compiler)?;
    let cargo_home = root.join("cargo-home");
    fs::create_dir_all(&cargo_home)?;
    fs::write(
        cargo_home.join("config.toml"),
        "[env]\nRSTEST_BDD_PROBE = { value = \"parent\", force = true }\n",
    )?;
    write_near_probe_config(&root, "one")?;
    let environment = env_from_vars(
        vec![
            ("RUSTC".into(), compiler.as_os_str().to_os_string()),
            ("CARGO_HOME".into(), cargo_home.into_os_string()),
            ("RSTEST_BDD_PROBE".into(), "child".into()),
        ],
        Some(&target),
        ProfileDestination::Caller,
    )?;
    let family = preparation(&root, &environment, "v", "hash")?;

    prepare_now(&family, || Ok(PreparationSummary::default()))?;
    assert_eq!(
        admit(&family, true)?,
        Admission::Reusable,
        "the probe must identify the compiler under the merged value, so the fresh stamp is reusable"
    );
    assert_eq!(
        ensure_prepared_building(&family, true, || panic!("a fresh stamp must be reused"))?,
        PreparationOutcome::Reused,
        "the control must show the stamp accepted before the nearer value changes"
    );

    write_near_probe_config(&root, "two")?;
    assert_eq!(
        admit(&family, true)?,
        Admission::NotPrepared,
        "the read-only query must see the changed merged environment"
    );
    let error =
        ensure_prepared_building(&family, true, || panic!("a timed test must never prepare"))
            .expect_err("a changed merged [env] identity must invalidate the stamp");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "under nextest a stale stamp is a fail-fast refusal: {error}"
    );
    Ok(())
}

#[test]
fn a_configuration_environment_change_refuses_the_stamp() -> io::Result<()> {
    // Cargo applies `[env]` to its `rustc -vV` invocation, so changing that
    // table changes the compiler identity even though the compiler path and
    // the child environment are identical. The probe must record the effective
    // environment for the gate to refuse the old stamp.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let target = root.join("target");
    populate_profile(&target)?;
    let compiler = root.join("tools/rustc");
    write_env_compiler(&compiler)?;
    write_probe_config(&root, "one")?;
    let environment = env_from_vars(
        vec![(
            "CARGO_HOME".into(),
            root.join("cargo-home").into_os_string(),
        )],
        Some(&target),
        ProfileDestination::Caller,
    )?;
    let family = preparation(&root, &environment, "v", "hash")?;

    prepare_now(&family, || Ok(PreparationSummary::default()))?;
    assert_eq!(
        admit(&family, true)?,
        Admission::Reusable,
        "the fresh stamp must be reusable"
    );
    assert_eq!(
        ensure_prepared_building(&family, true, || panic!("a fresh stamp must be reused"))?,
        PreparationOutcome::Reused,
        "the control must show the stamp accepted before the environment change"
    );

    write_probe_config(&root, "two")?;
    assert_eq!(
        admit(&family, true)?,
        Admission::NotPrepared,
        "the read-only query must see the changed compiler environment"
    );
    let error =
        ensure_prepared_building(&family, true, || panic!("a timed test must never prepare"))
            .expect_err("a changed [env] compiler identity must invalidate the stamp");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "under nextest a stale stamp is a fail-fast refusal: {error}"
    );
    Ok(())
}

#[test]
fn a_typed_override_change_refuses_the_stamp() -> io::Result<()> {
    // Cargo reads `CARGO_ENV_RSTEST_BDD_PROBE` over the file's `[env]` entry.
    // If the probe ignored the override, both identities would read the file
    // value and changing the override would leave the stamp reusable.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let target = root.join("target");
    populate_profile(&target)?;
    let compiler = root.join("tools/rustc");
    write_env_compiler(&compiler)?;
    write_probe_config(&root, "file")?;
    let build_family = |override_value: &str| -> io::Result<Preparation> {
        let environment = env_from_vars(
            vec![
                (
                    "CARGO_HOME".into(),
                    root.join("cargo-home").into_os_string(),
                ),
                ("CARGO_ENV_RSTEST_BDD_PROBE".into(), override_value.into()),
            ],
            Some(&target),
            ProfileDestination::Caller,
        )?;
        preparation(&root, &environment, "v", "hash")
    };
    let family = build_family("one")?;

    prepare_now(&family, || Ok(PreparationSummary::default()))?;
    assert_eq!(
        admit(&family, true)?,
        Admission::Reusable,
        "the probe must identify the compiler under the override, so the fresh stamp is reusable"
    );

    let family = build_family("two")?;
    assert_eq!(
        admit(&family, true)?,
        Admission::NotPrepared,
        "the read-only query must see the changed typed override"
    );
    let error =
        ensure_prepared_building(&family, true, || panic!("a timed test must never prepare"))
            .expect_err("a changed typed override must invalidate the stamp");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "under nextest a stale stamp is a fail-fast refusal: {error}"
    );
    Ok(())
}

#[test]
fn a_field_override_change_refuses_the_stamp() -> io::Result<()> {
    // Cargo reads `CARGO_ENV_<KEY>_FORCE` for an entry's `force` field, so the
    // environment it applies to `rustc -vV` changes when that override
    // changes. A probe that read only the file would keep both identities
    // identical and leave the stamp reusable.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let target = root.join("target");
    populate_profile(&target)?;
    let compiler = root.join("tools/rustc");
    write_env_compiler(&compiler)?;
    let cargo = root.join(".cargo");
    fs::create_dir_all(&cargo)?;
    fs::write(
        cargo.join("config.toml"),
        "[build]\nrustc = \"tools/rustc\"\n[env]\nRSTEST_BDD_PROBE = { value = \"file\" }\n",
    )?;
    let build_family = |force: &str| -> io::Result<Preparation> {
        let environment = env_from_vars(
            vec![
                (
                    "CARGO_HOME".into(),
                    root.join("cargo-home").into_os_string(),
                ),
                ("CARGO_ENV_RSTEST_BDD_PROBE_FORCE".into(), force.into()),
                ("RSTEST_BDD_PROBE".into(), "child".into()),
            ],
            Some(&target),
            ProfileDestination::Caller,
        )?;
        preparation(&root, &environment, "v", "hash")
    };

    prepare_now(
        &build_family("false")?,
        || Ok(PreparationSummary::default()),
    )?;
    let unforced = build_family("false")?;
    assert_eq!(
        admit(&unforced, true)?,
        Admission::Reusable,
        "the child's value wins while the override leaves force off"
    );

    let forced = build_family("true")?;
    assert_eq!(
        admit(&forced, true)?,
        Admission::NotPrepared,
        "the read-only query must see the changed field override"
    );
    let error =
        ensure_prepared_building(&forced, true, || panic!("a timed test must never prepare"))
            .expect_err("a changed field override must invalidate the stamp");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "under nextest a stale stamp is a fail-fast refusal: {error}"
    );
    Ok(())
}
