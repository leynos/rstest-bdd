//! Compiler-selection precedence.
//!
//! The selected program is the only observable, so the cases live beside the
//! resolver rather than in a separate fixture tree.

use std::{ffi::OsString, path::PathBuf};

use rstest_bdd_harness::nested_cargo;

use super::compiler_program;

/// The compiler selected from the environment.
///
/// Cargo checks `RUSTC` before `build.rustc`, whose environment alias is
/// `CARGO_BUILD_RUSTC`. With both set, the build runs the `RUSTC`
/// compiler, so an in-place replacement of that compiler must move the
/// key.
#[test]
fn rustc_wins_over_the_build_rustc_alias() -> eyre::Result<()> {
    let first = std::env::temp_dir().join("first-rustc");
    let second = std::env::temp_dir().join("second-rustc");
    let fallback = std::env::temp_dir();
    let environment = nested_cargo::env_from_vars(
        vec![
            (OsString::from("RUSTC"), first.as_os_str().to_owned()),
            (
                OsString::from("CARGO_BUILD_RUSTC"),
                second.as_os_str().to_owned(),
            ),
        ],
        Some(fallback.as_path()),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let selected = compiler_program(&environment)?;
    assert_eq!(
        selected,
        PathBuf::from(&first),
        "RUSTC must take precedence over CARGO_BUILD_RUSTC"
    );
    Ok(())
}

/// A spent budget refuses before either target probe.
///
/// The probes share the caller's deadline, so a shim that stalls cannot
/// outlast the timed gate's budget in the lazy `cargo test` path.
#[test]
fn a_spent_deadline_refuses_before_probing_the_target() -> eyre::Result<()> {
    let fallback = std::env::temp_dir();
    let environment = nested_cargo::env_from_vars(
        vec![],
        Some(fallback.as_path()),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let error = super::target_selection(
        &environment,
        nested_cargo::Deadline::starting_now(std::time::Duration::ZERO),
    )
    .expect_err("a spent deadline must refuse the target probes");
    assert!(
        format!("{error:#}").contains("deadline expired"),
        "the refusal must name the spent deadline: {error:#}"
    );
    Ok(())
}

/// A `CARGO_BUILD_RUSTC` value is used when `RUSTC` is absent.
#[test]
fn the_build_rustc_alias_is_used_without_rustc() -> eyre::Result<()> {
    let selected_path = std::env::temp_dir().join("alias-rustc");
    let fallback = std::env::temp_dir();
    let environment = nested_cargo::env_from_vars(
        vec![(
            OsString::from("CARGO_BUILD_RUSTC"),
            selected_path.as_os_str().to_owned(),
        )],
        Some(fallback.as_path()),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let selected = compiler_program(&environment)?;
    assert_eq!(
        selected,
        PathBuf::from(&selected_path),
        "CARGO_BUILD_RUSTC must select the compiler when RUSTC is unset"
    );
    Ok(())
}

/// A specification is named by its file stem, as Cargo names it.
///
/// `llvm-target` may differ from the file's stem, and Cargo compares platform
/// expressions against the stem, so the recorded selection must use it too.
#[test]
fn a_specification_is_named_by_its_file_stem() -> eyre::Result<()> {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("my-board.json");
    std::fs::write(&path, r#"{"llvm-target":"aarch64-unknown-none"}"#)?;
    let name = super::specification_name(&path)?;
    assert_eq!(
        name, "my-board",
        "the selection must use Cargo's short name, not the llvm-target"
    );
    Ok(())
}

/// `host-tuple` resolves to the compiler's host, not to itself.
///
/// Passing the placeholder to `rustc --target` would name no known target, so
/// the record must carry the host triple and the host cfg.
#[test]
fn the_host_tuple_placeholder_selects_the_host() -> eyre::Result<()> {
    let fallback = std::env::temp_dir();
    let environment = nested_cargo::env_from_vars(
        vec![(
            OsString::from("CARGO_BUILD_TARGET"),
            OsString::from("host-tuple"),
        )],
        Some(fallback.as_path()),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let selection = super::target_selection(
        &environment,
        nested_cargo::Deadline::starting_now(std::time::Duration::from_secs(120)),
    )?;
    let Some(target) = selection.targets.first() else {
        return Err(eyre::eyre!(
            "the placeholder must select exactly one target"
        ));
    };
    assert_eq!(
        target.name, selection.host,
        "`host-tuple` must substitute the compiler's host triple"
    );
    assert_eq!(
        target.cfg, selection.host_cfg,
        "the substituted target must use the host cfg"
    );
    Ok(())
}

/// A symlinked specification is named after the file it resolves to.
///
/// Cargo canonicalizes the JSON path before taking its stem, so an alias must
/// not become the name platform expressions are matched against.
#[cfg(unix)]
#[test]
fn a_symlinked_specification_is_named_after_its_target() -> eyre::Result<()> {
    let scratch = tempfile::tempdir()?;
    let actual = scratch.path().join("actual.json");
    std::fs::write(&actual, "{}")?;
    let alias = scratch.path().join("alias.json");
    std::os::unix::fs::symlink(&actual, &alias)?;
    let alias = alias.to_string_lossy();
    let path = super::specification_path(&alias)?
        .ok_or_else(|| eyre::eyre!("the symlinked specification must resolve"))?;
    assert_eq!(
        super::specification_name(&path)?,
        "actual",
        "the name must come from the canonical file, not the symlink"
    );
    Ok(())
}

/// The extensionless configuration selects the compiler, as it does for Cargo.
#[test]
fn the_extensionless_configuration_selects_the_compiler() -> eyre::Result<()> {
    let scratch = tempfile::tempdir()?;
    let cargo = scratch.path().join(".cargo");
    std::fs::create_dir_all(&cargo)?;
    std::fs::write(cargo.join("config.toml"), "build.rustc = \"toml-rustc\"\n")?;
    std::fs::write(cargo.join("config"), "build.rustc = \"plain-rustc\"\n")?;
    let configs = nested_cargo::cargo_config_inputs_from(scratch.path(), scratch.path())?;
    let selected = super::configured_compiler_from(&configs)?
        .ok_or_else(|| eyre::eyre!("the extensionless configuration must name a compiler"))?;
    assert_eq!(
        selected,
        PathBuf::from("plain-rustc"),
        "Cargo reads `config`, so its build.rustc must be the compiler probed"
    );
    Ok(())
}
