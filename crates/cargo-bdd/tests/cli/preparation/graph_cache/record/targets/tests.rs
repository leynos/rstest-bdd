//! Configured target discovery and merging.

use std::{ffi::OsString, path::Path};

use rstest_bdd_harness::nested_cargo;

use super::{ConfiguredTargets, configured_targets, effective_target, resolve_effective_target};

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

#[test]
fn the_extensionless_configuration_wins_when_both_exist() -> eyre::Result<()> {
    // Cargo reads `.cargo/config` alone when both spellings are present, so a
    // merge must not combine targets Cargo never considers together.
    let scratch = tempfile::tempdir()?;
    let cargo = scratch.path().join(".cargo");
    std::fs::create_dir_all(&cargo)?;
    std::fs::write(
        cargo.join("config.toml"),
        "build.target = \"x86_64-unknown-linux-gnu\"\n",
    )?;
    std::fs::write(
        cargo.join("config"),
        "build.target = \"aarch64-unknown-linux-gnu\"\n",
    )?;
    let targets = resolved(configured_targets(scratch.path(), scratch.path())?);
    assert_eq!(
        targets,
        vec!["aarch64-unknown-linux-gnu".to_owned()],
        "the extensionless configuration must be the only one merged"
    );
    Ok(())
}

#[test]
fn an_environment_value_joins_a_configured_array() -> eyre::Result<()> {
    // Cargo joins the environment value to an existing array, and the whole
    // merged list resolves from the configuration's root, including the
    // environment's relative specification.
    let scratch = tempfile::tempdir()?;
    let configured = ConfiguredTargets::List {
        root: scratch.path().to_path_buf(),
        values: vec!["config.json".to_owned()],
    };
    let target = resolve_effective_target(
        Some(configured),
        Some("env.json another-triple".to_owned()),
        scratch.path(),
    )
    .ok_or_else(|| eyre::eyre!("the merged target must be effective"))?;
    assert_eq!(
        target.values().len(),
        3,
        "the array, both environment entries and the triple must survive"
    );
    for value in target.values().iter().take(2) {
        assert_eq!(
            std::fs::canonicalize(
                Path::new(value)
                    .parent()
                    .ok_or_else(|| eyre::eyre!("a specification must have a parent"))?
            )?,
            std::fs::canonicalize(scratch.path())?,
            "a merged specification must resolve from the list's definition: {value}"
        );
    }
    assert_eq!(
        target.values().get(2).map(String::as_str),
        Some("another-triple"),
        "a target triple must be preserved verbatim"
    );
    Ok(())
}

#[test]
fn a_rust_target_path_specification_is_hashed_by_content() -> eyre::Result<()> {
    // A bare target name can resolve through `RUST_TARGET_PATH`; editing that
    // file changes the graph without changing the configured value.
    let scratch = tempfile::tempdir()?;
    let board = scratch.path().join("board.json");
    std::fs::write(&board, "{}")?;
    let environment = nested_cargo::env_from_vars(
        vec![(
            OsString::from("RUST_TARGET_PATH"),
            scratch.path().as_os_str().to_owned(),
        )],
        Some(Path::new("/fixture-target")),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let values = vec!["board".to_owned()];
    let first = super::specification_hashes_of(&environment, &values)?;
    std::fs::write(&board, "{\"llvm-target\":\"aarch64-unknown-none\"}")?;
    let second = super::specification_hashes_of(&environment, &values)?;
    assert!(
        !first.is_empty() && first != second,
        "a RUST_TARGET_PATH specification must be hashed by content"
    );
    Ok(())
}

#[test]
fn a_padded_specification_is_classified_after_trimming() -> eyre::Result<()> {
    let scratch = tempfile::tempdir()?;
    let configured = ConfiguredTargets::List {
        root: scratch.path().to_path_buf(),
        values: vec![
            " board.json ".to_owned(),
            " x86_64-unknown-linux-gnu ".to_owned(),
        ],
    };
    let target = resolve_effective_target(Some(configured), None, scratch.path())
        .ok_or_else(|| eyre::eyre!("the configured target must be effective"))?;
    assert_eq!(
        target.values(),
        &[
            scratch
                .path()
                .join("board.json")
                .to_string_lossy()
                .into_owned(),
            "x86_64-unknown-linux-gnu".to_owned(),
        ],
        "Cargo trims a target before classifying it"
    );
    Ok(())
}

#[test]
fn a_relative_target_lookup_path_resolves_from_the_working_directory() -> eyre::Result<()> {
    // Rustc resolves a relative `RUST_TARGET_PATH` entry against the command's
    // working directory, not the test process's own directory.
    let scratch = tempfile::tempdir()?;
    let board = scratch.path().join("board.json");
    std::fs::write(&board, "{}")?;
    let environment = nested_cargo::env_from_vars(
        vec![(OsString::from("RUST_TARGET_PATH"), OsString::from("."))],
        Some(Path::new("/fixture-target")),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let values = vec!["board".to_owned()];
    let first =
        super::specifications::specification_hashes_in(&environment, &values, scratch.path())?;
    std::fs::write(&board, "{\"llvm-target\":\"aarch64-unknown-none\"}")?;
    let second =
        super::specifications::specification_hashes_in(&environment, &values, scratch.path())?;
    assert!(
        !first.is_empty() && first != second,
        "a relative lookup entry must resolve from the command's directory and be hashed"
    );
    Ok(())
}
