//! The opt-in `local-deep-queue` profile's contracts.
//!
//! `make prepare-nested-fixtures DEEP_QUEUE_PREPARE=1` selects this profile
//! for the trybuild fixture warm-up only. It exists for development hosts whose
//! shared compile-admission queue is deep enough that a cold trybuild tree
//! outlasts the default 20-minute period while the build is still healthy.
//!
//! The profile only helps if nextest applies its one override to exactly the
//! binaries the default trybuild override names, and if both ceilings exceed
//! the default ones they replace. A missing profile, a drifted filter, or a
//! value copied from the default profile would leave the host failing exactly
//! where it failed before, so each is asserted here. The parent module owns the
//! default policy; this module compares against it rather than restating it.

use std::{error::Error, io};

use toml::Value;

use super::{
    default_global_timeout,
    default_overrides,
    duration_seconds,
    nextest_configuration,
    trybuild_override_candidates,
};

/// The opt-in profile `DEEP_QUEUE_PREPARE=1` selects.
const DEEP_QUEUE_PROFILE: &str = "local-deep-queue";

/// The per-test period under [`DEEP_QUEUE_PROFILE`].
const DEEP_QUEUE_PREPARATION_PERIOD: &str = "480m";

/// The run-level budget under [`DEEP_QUEUE_PROFILE`].
const DEEP_QUEUE_GLOBAL_TIMEOUT: &str = "1440m";

/// The deep queue profile schedules exactly the default trybuild binaries.
#[test]
fn deep_queue_profile_reaches_exactly_the_trybuild_binaries() -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    let deep_override = single_deep_queue_override(&configuration)?;
    let default_trybuild_override = default_trybuild_override(&configuration)?;

    assert_eq!(
        deep_override.get("filter").and_then(Value::as_str),
        default_trybuild_override
            .get("filter")
            .and_then(Value::as_str),
        "the deep queue override must select the binaries of the default trybuild override, or \
         the preparation warms a tree the timed suite does not use",
    );
    assert_eq!(
        deep_override.get("test-group").and_then(Value::as_str),
        Some("cargo-spawning"),
        "the deep queue override must keep its binaries in the cargo-spawning group",
    );
    let slow_timeout = slow_timeout(deep_override)?;
    assert_eq!(
        slow_timeout
            .get("terminate-after")
            .and_then(Value::as_integer),
        Some(1),
        "the deep queue override must terminate after one slow-timeout period",
    );
    assert_eq!(
        slow_timeout.get("grace-period").and_then(Value::as_str),
        Some("5s"),
        "the deep queue override must retain the five-second grace period",
    );
    Ok(())
}

/// The deep queue ceilings outlast the default ones they replace.
#[test]
fn deep_queue_profile_outlasts_the_default_budgets() -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    let deep_period = period(single_deep_queue_override(&configuration)?)?;
    assert_eq!(
        deep_period, DEEP_QUEUE_PREPARATION_PERIOD,
        "the deep queue override must allow a {DEEP_QUEUE_PREPARATION_PERIOD} period, found \
         {deep_period}",
    );
    let default_period = period(default_trybuild_override(&configuration)?)?;
    let deep_period_seconds = duration_seconds(deep_period)?;
    assert!(
        deep_period_seconds > duration_seconds(default_period)?,
        "the deep queue period ({deep_period}) must exceed the default trybuild period \
         ({default_period}), or the opt-in rescues nothing",
    );

    let deep_global = deep_queue_profile(&configuration)?
        .get("global-timeout")
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other("profile.local-deep-queue must set global-timeout"))?;
    assert_eq!(
        deep_global, DEEP_QUEUE_GLOBAL_TIMEOUT,
        "the deep queue profile must allow a {DEEP_QUEUE_GLOBAL_TIMEOUT} run, found {deep_global}",
    );
    let deep_global_seconds = duration_seconds(deep_global)?;
    let default_global = default_global_timeout(&configuration)?;
    assert!(
        deep_global_seconds > duration_seconds(default_global)?,
        "the deep queue run ceiling ({deep_global}) must exceed the default ceiling \
         ({default_global})",
    );
    assert!(
        deep_global_seconds > deep_period_seconds,
        "the deep queue run ceiling ({deep_global}) must outlast its per-test period \
         ({deep_period}), or nextest kills the run before the test can finish",
    );
    Ok(())
}

/// Return the `profile.local-deep-queue` table.
fn deep_queue_profile(configuration: &Value) -> Result<&toml::value::Table, io::Error> {
    configuration
        .get("profile")
        .and_then(Value::as_table)
        .and_then(|profiles| profiles.get(DEEP_QUEUE_PROFILE))
        .and_then(Value::as_table)
        .ok_or_else(|| {
            io::Error::other("nextest configuration must contain profile.local-deep-queue")
        })
}

/// Return the deep queue profile's only override.
fn single_deep_queue_override(configuration: &Value) -> Result<&Value, io::Error> {
    let overrides = deep_queue_profile(configuration)?
        .get("overrides")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("profile.local-deep-queue must contain overrides"))?;
    match overrides.as_slice() {
        [only] => Ok(only),
        _ => Err(io::Error::other(format!(
            "profile.local-deep-queue must contain exactly one override, found {}",
            overrides.len()
        ))),
    }
}

/// Return the default profile's trybuild override.
pub(super) fn default_trybuild_override(configuration: &Value) -> Result<&Value, io::Error> {
    let overrides = default_overrides(configuration)?;
    match trybuild_override_candidates(overrides).as_slice() {
        [index] => overrides
            .get(*index)
            .ok_or_else(|| io::Error::other("the trybuild override index must be in range")),
        candidates => Err(io::Error::other(format!(
            "expected exactly one default trybuild override, found {}",
            candidates.len()
        ))),
    }
}

/// Return an override's `slow-timeout` table.
fn slow_timeout(override_value: &Value) -> Result<&toml::value::Table, io::Error> {
    override_value
        .get("slow-timeout")
        .and_then(Value::as_table)
        .ok_or_else(|| io::Error::other("the override must contain a slow-timeout table"))
}

/// Return an override's `slow-timeout` period.
pub(super) fn period(override_value: &Value) -> Result<&str, io::Error> {
    slow_timeout(override_value)?
        .get("period")
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other("the override's slow-timeout must name a period"))
}
