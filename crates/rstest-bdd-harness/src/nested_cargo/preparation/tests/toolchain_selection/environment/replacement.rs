//! Same-path compiler replacement under Cargo's `[env]` overrides.
//!
//! The parent module covers changes to the environment. These cases hold the
//! configuration, the override and the compiler's path constant and replace
//! the compiler in place, so only the probed identity can distinguish the two
//! toolchains. One case makes that discrimination explicit by giving the
//! replacement a different identity only for the value the table forces.

use std::{fs, io};

use super::super::{
    Admission,
    PreparationSummary,
    ProfileDestination,
    admit,
    ensure_prepared_building,
    env_from_vars,
    populate_profile,
    preparation,
    prepare_now,
};
use crate::nested_cargo::preparation::test_shims::{
    write_compiler,
    write_env_compiler,
    write_script,
};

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
        concat!(
            "if [ \"$RSTEST_BDD_PROBE\" = \"file\" ]; then\n",
            "  printf 'release: file-v2\\ncommit-hash: env\\nhost: host\\n'\n",
            "else\n",
            "  printf 'release: %s\\ncommit-hash: env\\nhost: host\\n' \"$RSTEST_BDD_PROBE\"\n",
            "fi"
        ),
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
