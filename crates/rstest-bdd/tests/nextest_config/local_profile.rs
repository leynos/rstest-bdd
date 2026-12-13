//! The `local` profile's contracts.
//!
//! `make test` selects `profile.local` for its nextest pass. The profile
//! exists for development hosts, where a compile test can spend most of its
//! period waiting for a compile slot behind other builds. It only helps if
//! its one override reaches exactly the binaries of the default trybuild
//! override and if both ceilings exceed the default ones they replace, so
//! each is asserted here against the default policy the parent module owns.

use std::{error::Error, io};

use toml::Value;

use super::{
    deep_queue_profile::{default_trybuild_override, period},
    default_global_timeout,
    duration_seconds,
    nextest_configuration,
};

/// The profile `make test` selects.
const LOCAL_PROFILE: &str = "local";

/// The local override schedules exactly the default trybuild binaries.
#[test]
fn local_profile_reaches_exactly_the_trybuild_binaries() -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    let local_override = single_local_override(&configuration)?;
    assert_eq!(
        local_override.get("filter").and_then(Value::as_str),
        default_trybuild_override(&configuration)?
            .get("filter")
            .and_then(Value::as_str),
        "the local override must select the binaries of the default trybuild override",
    );
    assert_eq!(
        local_override.get("test-group").and_then(Value::as_str),
        Some("cargo-spawning"),
        "the local override must keep its binaries in the cargo-spawning group",
    );
    Ok(())
}

/// The local ceilings outlast the default ones they replace.
#[test]
fn local_profile_outlasts_the_default_budgets() -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    let local_period = period(single_local_override(&configuration)?)?;
    let default_period = period(default_trybuild_override(&configuration)?)?;
    let local_period_seconds = duration_seconds(local_period)?;
    assert!(
        local_period_seconds > duration_seconds(default_period)?,
        "the local period ({local_period}) must exceed the default trybuild period \
         ({default_period}), or a loaded host fails where it failed before",
    );

    let local_global = local_profile(&configuration)?
        .get("global-timeout")
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other("profile.local must set global-timeout"))?;
    let local_global_seconds = duration_seconds(local_global)?;
    let default_global = default_global_timeout(&configuration)?;
    assert!(
        local_global_seconds > duration_seconds(default_global)?,
        "the local run ceiling ({local_global}) must exceed the default ceiling ({default_global})",
    );
    assert!(
        local_global_seconds > local_period_seconds,
        "the local run ceiling ({local_global}) must outlast its per-test period \
         ({local_period}), or nextest kills the run before the test can finish",
    );
    Ok(())
}

/// Return the `profile.local` table.
fn local_profile(configuration: &Value) -> Result<&toml::value::Table, io::Error> {
    configuration
        .get("profile")
        .and_then(Value::as_table)
        .and_then(|profiles| profiles.get(LOCAL_PROFILE))
        .and_then(Value::as_table)
        .ok_or_else(|| io::Error::other("nextest configuration must contain profile.local"))
}

/// Return the local profile's only override.
fn single_local_override(configuration: &Value) -> Result<&Value, io::Error> {
    let overrides = local_profile(configuration)?
        .get("overrides")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("profile.local must contain overrides"))?;
    match overrides.as_slice() {
        [only] => Ok(only),
        _ => Err(io::Error::other(format!(
            "profile.local must contain exactly one override, found {}",
            overrides.len()
        ))),
    }
}
