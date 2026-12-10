//! Tests for the discovery-source adapter that preserves relative homes.
//!
//! `OrthoConfig` v0.12's subcommand path discovery rejects a relative or
//! drive-less rooted home, because it has no working directory to anchor one.
//! These cases pin the adapter that resolves the value against the discovery
//! source's working directory before the loader sees it.

use std::path::PathBuf;

use eyre::WrapErr;
use ortho_config::{EnvSource, MapEnv};
use proptest::prelude::*;
use rstest::rstest;

use super::super::AbsoluteHomeEnv;

/// A relative home is resolved against the discovery working directory.
#[rstest]
fn relative_home_values_are_resolved_before_discovery() -> eyre::Result<()> {
    let directory = tempfile::tempdir().wrap_err("test setup should create a directory")?;
    let source = AbsoluteHomeEnv::new(
        MapEnv::new()
            .with_var("HOME", "relative-home")
            .with_var("USERPROFILE", "relative-profile")
            .with_current_dir(directory.path()),
    );

    let home = source
        .get("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| eyre::eyre!("relative HOME should resolve"))?;
    assert_eq!(
        home,
        directory.path().join("relative-home"),
        "a relative HOME should be anchored to the discovery directory"
    );
    assert!(home.is_absolute(), "the resolved HOME should be absolute");

    let profile = source
        .get("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| eyre::eyre!("relative USERPROFILE should resolve"))?;
    assert_eq!(
        profile,
        directory.path().join("relative-profile"),
        "a relative USERPROFILE should be anchored to the discovery directory"
    );
    assert!(
        profile.is_absolute(),
        "the resolved USERPROFILE should be absolute"
    );
    Ok(())
}

/// An already absolute home is returned unchanged.
#[rstest]
fn absolute_home_values_are_returned_unchanged() {
    let absolute = std::env::temp_dir().join("cargo-bdd-absolute-home");
    let source = AbsoluteHomeEnv::new(MapEnv::new().with_var("HOME", &absolute));
    assert_eq!(
        source.get("HOME"),
        Some(absolute.into_os_string()),
        "an absolute HOME should not be rewritten"
    );
}

/// Every generated relative home resolves beneath the discovery directory.
///
/// The adapter's contract is an invariant over path strings, not only the
/// named shapes in the example cases; without the adapter the value would stay
/// relative and fail the first assertion.
#[test]
fn relative_home_values_are_always_anchored() {
    proptest!(|(components in prop::collection::vec("[A-Za-z0-9_-]{1,8}", 1..4))| {
        let directory = tempfile::tempdir().expect("test setup should create a directory");
        let relative = components.join("/");
        let source = AbsoluteHomeEnv::new(
            MapEnv::new()
                .with_var("HOME", &relative)
                .with_current_dir(directory.path()),
        );
        let home = source
            .get("HOME")
            .map(PathBuf::from)
            .expect("a generated relative HOME should resolve");
        prop_assert!(
            home.is_absolute(),
            "a resolved relative home should be absolute: {home:?}"
        );
        prop_assert!(
            home.starts_with(directory.path()),
            "a resolved relative home should stay beneath the discovery directory: {home:?}"
        );
    });
}

/// A drive-less rooted home keeps the working directory's drive.
#[cfg(windows)]
#[rstest]
fn drive_less_rooted_home_keeps_the_working_directory_drive() -> eyre::Result<()> {
    let directory = tempfile::tempdir().wrap_err("test setup should create a directory")?;
    let source = AbsoluteHomeEnv::new(
        MapEnv::new()
            .with_var("HOME", r"\cargo-bdd-home")
            .with_current_dir(directory.path()),
    );
    let home = source
        .get("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| eyre::eyre!("drive-less rooted HOME should resolve"))?;
    assert!(home.is_absolute(), "the resolved HOME should be absolute");
    assert_eq!(
        home,
        directory.path().join(r"\cargo-bdd-home"),
        "a drive-less rooted HOME should keep the discovery directory's drive"
    );
    Ok(())
}
