//! Configured target discovery and merging.

use std::{ffi::OsString, path::Path};

use rstest_bdd_harness::nested_cargo;

use super::{ConfiguredTargets, configured_targets, effective_target};

/// A scratch configuration naming `build.target`.
fn scratch_config(value: &str) -> eyre::Result<tempfile::TempDir> {
    let scratch = tempfile::tempdir()?;
    let cargo = scratch.path().join(".cargo");
    std::fs::create_dir_all(&cargo)?;
    std::fs::write(cargo.join("config.toml"), value)?;
    Ok(scratch)
}

/// The resolved values of an optional merged configuration.
fn resolved(targets: Option<ConfiguredTargets>) -> Vec<String> {
    targets.map_or_else(Vec::new, |targets| targets.resolved_values())
}

#[test]
fn the_configured_target_is_discovered() -> eyre::Result<()> {
    let scratch = scratch_config("build.target = \"aarch64-unknown-linux-gnu\"\n")?;
    let target = resolved(configured_targets(scratch.path(), scratch.path())?);
    assert_eq!(
        target,
        vec!["aarch64-unknown-linux-gnu".to_owned()],
        "the nearest configuration's build.target must be selected"
    );
    Ok(())
}

#[test]
fn every_configured_target_in_an_array_is_returned() -> eyre::Result<()> {
    let scratch = scratch_config(
        "build.target = [\"x86_64-unknown-linux-gnu\", \"aarch64-unknown-linux-gnu\"]\n",
    )?;
    let targets = resolved(configured_targets(scratch.path(), scratch.path())?);
    assert_eq!(
        targets,
        vec![
            "x86_64-unknown-linux-gnu".to_owned(),
            "aarch64-unknown-linux-gnu".to_owned(),
        ],
        "a target array must be resolved in full, not reduced to its first entry"
    );
    Ok(())
}

#[test]
fn a_config_relative_specification_is_resolved() -> eyre::Result<()> {
    let scratch = scratch_config("build.target = \"target.json\"\n")?;
    std::fs::write(scratch.path().join("target.json"), "{}")?;
    let target = resolved(configured_targets(scratch.path(), scratch.path())?);
    let resolved = target
        .first()
        .ok_or_else(|| eyre::eyre!("the specification must resolve"))?;
    // The discovered configuration path is canonicalized by the harness,
    // which yields a `\\?\` verbatim path on Windows, so compare the
    // canonical forms rather than the temporary directory's spelling.
    assert_eq!(
        std::fs::canonicalize(resolved)?,
        std::fs::canonicalize(scratch.path().join("target.json"))?,
        "a relative specification must be resolved from the config root"
    );
    Ok(())
}

#[test]
fn arrays_from_two_configurations_are_joined() -> eyre::Result<()> {
    let scratch = tempfile::tempdir()?;
    let root_cargo = scratch.path().join(".cargo");
    std::fs::create_dir_all(&root_cargo)?;
    std::fs::write(
        root_cargo.join("config.toml"),
        "build.target = [\"x86_64-unknown-linux-gnu\"]\n",
    )?;
    let child = scratch.path().join("child");
    let child_cargo = child.join(".cargo");
    std::fs::create_dir_all(&child_cargo)?;
    std::fs::write(
        child_cargo.join("config.toml"),
        "build.target = [\"aarch64-unknown-linux-gnu\"]\n",
    )?;
    let targets = resolved(configured_targets(scratch.path(), &child)?);
    assert_eq!(
        targets,
        vec![
            "x86_64-unknown-linux-gnu".to_owned(),
            "aarch64-unknown-linux-gnu".to_owned(),
        ],
        "joined arrays must keep higher-precedence entries later, as Cargo does"
    );
    Ok(())
}

#[test]
fn a_merged_list_resolves_every_specification_from_its_definition() -> eyre::Result<()> {
    // The higher-precedence configuration defines the merged list, so both its
    // own relative specification and the ancestor's resolve from the child's
    // root. Resolving the ancestor's entry from the ancestor would name a
    // different file from the one Cargo probes.
    let scratch = tempfile::tempdir()?;
    let root_cargo = scratch.path().join(".cargo");
    std::fs::create_dir_all(&root_cargo)?;
    std::fs::write(
        root_cargo.join("config.toml"),
        "build.target = [\"ancestor.json\"]\n",
    )?;
    let child = scratch.path().join("child");
    let child_cargo = child.join(".cargo");
    std::fs::create_dir_all(&child_cargo)?;
    std::fs::write(
        child_cargo.join("config.toml"),
        "build.target = [\"child.json\"]\n",
    )?;
    let targets = resolved(configured_targets(scratch.path(), &child)?);
    assert_eq!(targets.len(), 2, "both configurations must contribute");
    for value in &targets {
        let parent = Path::new(value)
            .parent()
            .ok_or_else(|| eyre::eyre!("a specification must have a parent"))?;
        assert_eq!(
            std::fs::canonicalize(parent)?,
            std::fs::canonicalize(&child)?,
            "every entry must resolve from the merged list's definition: {value}"
        );
    }
    Ok(())
}

#[test]
fn a_single_environment_target_is_not_split() -> eyre::Result<()> {
    // With no configured list, Cargo reads the environment value as one
    // string target; whitespace splitting applies only when merging into an
    // existing array.
    let environment = nested_cargo::env_from_vars(
        vec![(
            OsString::from("CARGO_BUILD_TARGET"),
            OsString::from("aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu"),
        )],
        Some(Path::new("/fixture-target")),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let configured = effective_target(&environment)?
        .ok_or_else(|| eyre::eyre!("the environment target must be effective"))?;
    assert_eq!(
        configured.values(),
        &["aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu".to_owned()],
        "an environment-only value names a single target"
    );
    Ok(())
}
