//! The stamp gate under Cargo's `[env]` overrides.
//!
//! The selector cases in the parent module cover `RUSTC`, `CARGO_BUILD_RUSTC`
//! and `build.rustc`. These cover the environment Cargo applies on top: a
//! merged table and its option fields, and the typed overrides Cargo reads.
//! Each case prepares a family, changes only the environment, and checks both
//! the read-only query and the timed gate.

use std::{fs, io, path::Path};

use super::{
    super::populate_profile,
    Admission,
    Preparation,
    PreparationOutcome,
    PreparationSummary,
    ProfileDestination,
    admit,
    ensure_prepared_building,
    env_from_vars,
    preparation,
    prepare_now,
};
use crate::nested_cargo::preparation::test_shims::{
    write_compiler,
    write_env_compiler,
    write_script,
};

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
    // Cargo reads the lower-case `_force` override only because the table
    // defines `force`. With `false` the child's value wins; with `true` the
    // file's value does, so the identity Cargo fingerprints changes although
    // the compiler, its path and the configuration file are untouched.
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
        concat!(
            "[build]\nrustc = \"tools/rustc\"\n",
            "[env]\nRSTEST_BDD_PROBE = { value = \"file\", force = false }\n"
        ),
    )?;
    let build_family = |force: &str| -> io::Result<Preparation> {
        let environment = env_from_vars(
            vec![
                (
                    "CARGO_HOME".into(),
                    root.join("cargo-home").into_os_string(),
                ),
                ("CARGO_ENV_RSTEST_BDD_PROBE_force".into(), force.into()),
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
    assert_eq!(
        admit(&build_family("false")?, true)?,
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

#[test]
fn an_omitted_fields_override_leaves_the_stamp_reusable() -> io::Result<()> {
    // Cargo never reads an override for a field the table omits, so changing
    // it cannot change the environment Cargo applies. A probe that read it
    // would refuse a stamp the build would still reuse.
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
                ("CARGO_ENV_RSTEST_BDD_PROBE_force".into(), force.into()),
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
    assert_eq!(
        admit(&build_family("true")?, true)?,
        Admission::Reusable,
        "an override for a field the table omits must not invalidate the stamp"
    );
    Ok(())
}

#[test]
fn a_compiler_replaced_in_place_refuses_the_stamp_under_a_field_override() -> io::Result<()> {
    // The configuration, the override and the compiler's path are identical
    // before and after the replacement, so only the probed identity can tell
    // the two compilers apart. Looking only at the configuration text would
    // leave the stamp reusable and let the timed assertion rebuild inside its
    // own deadline.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let target = root.join("target");
    populate_profile(&target)?;
    let compiler = root.join("tools/rustc");
    write_compiler(&compiler, "one")?;
    let cargo = root.join(".cargo");
    fs::create_dir_all(&cargo)?;
    fs::write(
        cargo.join("config.toml"),
        concat!(
            "[build]\nrustc = \"tools/rustc\"\n",
            "[env]\nRSTEST_BDD_PROBE = { value = \"file\", force = false }\n"
        ),
    )?;
    let environment = env_from_vars(
        vec![
            (
                "CARGO_HOME".into(),
                root.join("cargo-home").into_os_string(),
            ),
            ("CARGO_ENV_RSTEST_BDD_PROBE_force".into(), "true".into()),
        ],
        Some(&target),
        ProfileDestination::Caller,
    )?;
    let family = preparation(&root, &environment, "v", "hash")?;

    prepare_now(&family, || Ok(PreparationSummary::default()))?;
    assert_eq!(
        admit(&family, true)?,
        Admission::Reusable,
        "the fresh stamp must be reusable under the field override"
    );

    write_compiler(&compiler, "two")?;
    assert_eq!(
        admit(&family, true)?,
        Admission::NotPrepared,
        "the read-only query must see the replaced compiler"
    );
    let error =
        ensure_prepared_building(&family, true, || panic!("a timed test must never prepare"))
            .expect_err("a compiler replaced at the same path must invalidate the stamp");
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "under nextest a stale stamp is a fail-fast refusal: {error}"
    );
    Ok(())
}

#[test]
fn a_replacement_is_seen_only_through_the_forced_value() -> io::Result<()> {
    // The child supplies `RSTEST_BDD_PROBE=child` and the table forces its own
    // `file` value, so Cargo hands the compiler `file` — not `child`. The
    // replacement compiler reports a different identity for `file` and an
    // identical one for `child`, so the stamp is refused only when the forced
    // value actually reaches the compiler. A probe that ignored `_force`
    // would identify `child` before and after and leave the stamp reusable.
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
        concat!(
            "[build]\nrustc = \"tools/rustc\"\n",
            "[env]\nRSTEST_BDD_PROBE = { value = \"file\", force = false }\n"
        ),
    )?;
    let environment = env_from_vars(
        vec![
            (
                "CARGO_HOME".into(),
                root.join("cargo-home").into_os_string(),
            ),
            ("CARGO_ENV_RSTEST_BDD_PROBE_force".into(), "true".into()),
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
        "the fresh stamp must be reusable while the forced value reaches the compiler"
    );

    // The replacement answers `file-v2` for the forced value and the same
    // `child` for the child's value, so only the forced path changes.
    write_script(
        &compiler,
        "if [ \"$RSTEST_BDD_PROBE\" = \"file\" ]; then\n  \
         printf 'release: file-v2\\ncommit-hash: env\\nhost: host\\n'\n\
         else\n  \
         printf 'release: %s\\ncommit-hash: env\\nhost: host\\n' \"$RSTEST_BDD_PROBE\"\n\
         fi",
    )?;
    assert_eq!(
        admit(&family, true)?,
        Admission::NotPrepared,
        "the read-only query must see the replacement through the forced value"
    );
    let error =
        ensure_prepared_building(&family, true, || panic!("a timed test must never prepare"))
            .expect_err(
                "a replacement visible only through the forced value must invalidate the stamp",
            );
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "under nextest a stale stamp is a fail-fast refusal: {error}"
    );
    Ok(())
}
