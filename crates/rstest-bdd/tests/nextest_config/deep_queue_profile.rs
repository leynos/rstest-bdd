//! The opt-in `local-deep-queue` profile's contracts.
//!
//! `make test DEEP_QUEUE_PREPARE=1` selects this profile for
//! `prepare-nested-fixtures` only. It is the answer to issue 1020: on a host
//! whose compile-admission queue stays deep for hours, the `local` profile's
//! 240-minute preparation period can expire while the trybuild family's nested
//! `cargo` is still issuing fresh `rustc` requests. The opt-in doubles that
//! per-test ceiling and raises the run ceiling, without moving any deadline a
//! timed assertion or a CI lane uses.
//!
//! The profile only helps if nextest reaches its one preparation override and
//! if both ceilings exceed the standard ones they replace. A missing profile,
//! a misspelt filter, or a value copied from `local` would leave the host
//! failing exactly where it failed before, so each is asserted here.
//!
//! # Why this is a separate module
//!
//! `local_profile` owns the always-selected local profile and the parent
//! module owns the default policy. This module owns the opt-in profile layered
//! above both, and compares its values against them rather than restating
//! them.

use std::{error::Error, io};

use rstest_bdd_harness::nested_cargo;
use toml::Value;

use super::{
    preparation::{assert_preparation_budget, single_preparation_override},
    support::{
        default_global_timeout,
        duration_seconds,
        nextest_configuration,
        profile_global_timeout,
        profile_overrides,
    },
};

/// The opt-in profile `make test DEEP_QUEUE_PREPARE=1` selects.
const DEEP_QUEUE_PROFILE: &str = "local-deep-queue";

/// The preparation period under [`DEEP_QUEUE_PROFILE`].
const DEEP_QUEUE_PREPARATION_PERIOD: &str = "480m";

/// The run-level budget under [`DEEP_QUEUE_PROFILE`].
const DEEP_QUEUE_GLOBAL_TIMEOUT: &str = "1440m";

/// The always-selected profile whose ceilings the opt-in extends.
const LOCAL_PROFILE: &str = "local";

/// The deep queue profile keeps the preparation policy and outlasts both
/// standard budgets.
#[test]
fn deep_queue_profile_outlasts_both_standard_preparation_budgets() -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    let deep_overrides = profile_overrides(&configuration, DEEP_QUEUE_PROFILE)?;
    let deep_override = single_preparation_override(deep_overrides)?;
    assert_preparation_budget(deep_override, DEEP_QUEUE_PREPARATION_PERIOD)?;
    assert_eq!(
        deep_override.get("priority").and_then(Value::as_integer),
        Some(100),
        "the deep queue preparation override must keep the preparation priority",
    );

    let deep_period = duration_seconds(DEEP_QUEUE_PREPARATION_PERIOD)?;
    let default_period = preparation_period_seconds(&configuration, "default")?;
    let local_period = preparation_period_seconds(&configuration, LOCAL_PROFILE)?;
    assert!(
        deep_period > default_period && deep_period > local_period,
        "the deep queue preparation period ({deep_period}s) must exceed the default \
         ({default_period}s) and local ({local_period}s) periods, or the opt-in rescues nothing",
    );

    let deep_global = profile_global_timeout(&configuration, DEEP_QUEUE_PROFILE)?;
    assert_eq!(
        deep_global, DEEP_QUEUE_GLOBAL_TIMEOUT,
        "the deep queue profile must allow a {DEEP_QUEUE_GLOBAL_TIMEOUT} run, found {deep_global}",
    );
    let deep_global_seconds = duration_seconds(deep_global)?;
    let local_global_seconds =
        duration_seconds(profile_global_timeout(&configuration, LOCAL_PROFILE)?)?;
    let default_global_seconds = duration_seconds(default_global_timeout(&configuration)?)?;
    assert!(
        deep_global_seconds > local_global_seconds && deep_global_seconds > default_global_seconds,
        "the deep queue run ceiling ({deep_global_seconds}s) must exceed the local \
         ({local_global_seconds}s) and default ({default_global_seconds}s) ceilings",
    );
    assert!(
        deep_global_seconds > deep_period,
        "the deep queue run ceiling ({deep_global_seconds}s) must outlast its preparation \
         period ({deep_period}s), or nextest kills the test before its assertions run",
    );
    Ok(())
}

/// The harness's named command bound still fires before the runner's period.
#[test]
fn deep_queue_preparation_period_keeps_the_command_bound_below_it() -> Result<(), Box<dyn Error>> {
    let period_seconds = duration_seconds(DEEP_QUEUE_PREPARATION_PERIOD)?;
    let sequential_commands = nested_cargo::MAX_SEQUENTIAL_COMMANDS;
    let command_seconds = nested_cargo::PREPARATION_COMMAND_TIMEOUT.as_secs();
    assert!(
        command_seconds * sequential_commands < period_seconds,
        "the {command_seconds}s per-command preparation bound times {sequential_commands} \
         sequential commands must stay below the deep queue period ({period_seconds}s), or \
         nextest kills the test before the named timeout error can report it",
    );
    assert!(
        period_seconds < duration_seconds(DEEP_QUEUE_GLOBAL_TIMEOUT)?,
        "the deep queue preparation period ({period_seconds}s) must stay below its run ceiling",
    );
    Ok(())
}

/// Return the preparation period, in seconds, that a named profile applies.
fn preparation_period_seconds(
    configuration: &Value,
    profile_name: &str,
) -> Result<u64, Box<dyn Error>> {
    let overrides = profile_overrides(configuration, profile_name)?;
    let override_value = single_preparation_override(overrides)?;
    let period = override_value
        .get("slow-timeout")
        .and_then(Value::as_table)
        .and_then(|slow_timeout| slow_timeout.get("period"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            io::Error::other(format!(
                "profile.{profile_name} preparation override must name a slow-timeout period"
            ))
        })?;
    Ok(duration_seconds(period)?)
}
