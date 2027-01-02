//! Integration contract for the workspace's nextest override and timeout budget
//! policy.
//!
//! The suite parses `.config/nextest.toml` with `toml` and asserts its timeout
//! policy, including `global-timeout` and the `cargo-spawning` thread limit.
//!
//! Five contracts are pinned here, the `local` profile's in `local_profile`,
//! and the opt-in `local-deep-queue` profile's in `deep_queue_profile`:
//!
//! * `preparation_nextest_override_preserves_timeout_contract` requires exactly one override to
//!   match `test(/nested_fixture_preparation$/)`, at an 80 m period with the same termination
//!   settings and group, and to be scheduled ahead of every other override (`priority` 100 against
//!   the default 0). It also requires the top-level `nextest-version` that `priority` needs, and
//!   that the preparation override is the first one in the file, so the first-match precedence rule
//!   keeps it authoritative if a future override ever matched the same tests.
//! * `nextest_override_preserves_timeout_contract` covers the `cargo-bdd` test binaries and the
//!   `nested_cargo_env` contract at 180 s, and the variant-admission, feature-rebuild and
//!   prelude-fixture binaries at 600 s. Every override retains its termination settings and
//!   `cargo-spawning` membership.
//! * `trybuild_nextest_override_preserves_timeout_contract` requires exactly one override to name
//!   any of the four compile-test binaries, and that override's filter to name all four and no
//!   others. It then requires the override to keep a 20 m `slow-timeout` period, `terminate-after =
//!   1`, a 5 s grace period and membership of the `cargo-spawning` group, and the default profile's
//!   `global-timeout` to exceed the period in seconds.
//! * `preparation_command_bound_fires_before_the_runner_kills_the_test` requires the per-command
//!   preparation timeout multiplied by the number of sequential commands a preparation test may run
//!   to stay below the preparation override's period, so the named timeout error that carries the
//!   child's captured output fires first.
//! * `nested_cargo_run_retains_cold_build_reserve` recomputes the R-6 sizing scenario from the
//!   periods the configuration applies: the preparation budget for the one cold compile, one cold
//!   CLI invocation, the `binary_test_support_cargo` example build, the rebuild lane's three
//!   scenarios and the prelude fixtures. It adds fourteen cold nested invocations at 19 s each and
//!   a 600 s reserve, then requires the default profile's `global-timeout` to cover the total, and
//!   the `cargo-spawning` group's `max-threads` to stay at 1 so nested builds keep serializing.
//!
//! The timed overrides are asserted at their exact periods rather than only
//! against the global timeout, because widening one is how a cold build gets
//! hidden instead of moved: the preparation override is the only place in the
//! file where a cold dependency build may spend a test's budget.
//!
//! The trybuild period is back at 20 m. It had been raised to 30 m on a
//! measurement of `step_macros_compile` compiling for 1119.268 s with
//! admission saturated — the work was real, not a hang. That work is now the
//! preparation test's: `nested_fixture_preparation` builds both trybuild modes
//! and the UI-lint clippy tree before these binaries run, so the timed body
//! meets a warm graph. Sizing the timed override for a cold compile would hide
//! the very cost this change moves, and `terminate-after` stays a hang
//! detector.
//!
//! The nested-Cargo binaries now carry a longer period: the preparation, the
//! `cargo-bdd` CLI smoke tests, `rstest-bdd-harness::binary_test_support_cargo`, the
//! variant-admission regression, the compile-test and rebuild-invalidation
//! families, and the prelude-fixture binary. Each was added because it shells
//! out to `cargo`; the first four were each found by a lane observation under
//! the default 60 s hang detector, `binary_test_support_cargo` being the last
//! of those, on run 43607129223. The prelude fixtures and the variant-admission
//! regression were registered with their override from the start, so that they
//! would not repeat the omission. A further nested-Cargo test must join this set
//! rather than inherit the default.
//!
//! The overrides, the group and the run-level ceiling are policy that a future
//! edit could break silently, so these assertions fail loudly instead. They
//! cover the two nextest tiers of the four-tier timeout budget: a per-test
//! `slow-timeout` compared against the whole-run `global-timeout`. The
//! coverage watchdog and the job `timeout-minutes` are the outer two tiers,
//! covered by the workflow contracts under `tests/workflow_contracts`;
//! `.config/nextest.toml` asks that suite and this file to be kept in step.
//!
//! Reading the parsed value is `support`'s job, attached with
//! `#[path = "nextest_config/support.rs"]` so Cargo does not also compile it as
//! a second test target. This module states the policy; that one finds the keys
//! it is stated about.
//!
//! The preparation override's own contracts — that it is the only match, that
//! it comes first, how it is scheduled, and its per-command bound — live in
//! `#[path = "nextest_config/preparation.rs"]`, for the same reason and to keep
//! this module inside its file-length budget. The five contracts listed above
//! are still pinned by this test binary; two of them are asserted there.

use std::{error::Error, io};

use rstest::rstest;
use toml::Value;

#[path = "nextest_config/support.rs"]
mod support;
use support::{
    binary_id_report,
    default_global_timeout,
    default_overrides,
    duration_seconds,
    nextest_configuration,
    test_group_max_threads,
    trybuild_override_candidates,
};

#[path = "nextest_config/preparation.rs"]
mod preparation;

#[path = "nextest_config/local_profile.rs"]
mod local_profile;

#[path = "nextest_config/deep_queue_profile.rs"]
mod deep_queue_profile;

const FEATURE_REBUILD_FILTER: &str = "binary_id(rstest-bdd::feature_rebuild_invalidation)";
const PRELUDE_FIXTURE_FILTER: &str = "binary_id(rstest-bdd::prelude_fixture)";
const CARGO_BDD_FILTER: &str = "binary_id(cargo-bdd::cli) | binary_id(cargo-bdd::invocation)";
const NESTED_CARGO_ENV_FILTER: &str = "binary_id(rstest-bdd-harness::nested_cargo_env)";
const VARIANT_ADMISSION_FILTER: &str = "binary_id(rstest-bdd-harness::variant_admission)";
const PREPARATION_FILTER: &str = "test(/nested_fixture_preparation$/)";
const BINARY_TEST_SUPPORT_FILTER: &str = "binary_id(rstest-bdd-harness::binary_test_support_cargo)";
/// The rebuild lane's three scenario tests.
const REBUILD_SCENARIO_TESTS: u64 = 3;
/// Cold-cache drift measured across the nested invocations in R-6.
///
/// Two more invocations arrived with the renamed and missing `rstest`
/// fixtures, and two more with the annotation-only rebuild run and its
/// restored baseline; all keep the per-invocation drift allowance.
const COLD_INVOCATIONS: u64 = 14;
const ADDITIONAL_SECONDS_PER_COLD_INVOCATION: u64 = 19;
/// Headroom the run-level ceiling must keep above the projection.
const MINIMUM_RESERVE_SECONDS: u64 = 600;

/// Expected timeout settings owned by this integration test.
///
/// Keep these expectations local to this module; they describe the workspace's
/// nextest policy rather than application configuration.
#[derive(Clone, Copy)]
struct TimeoutExpectation {
    test_name: &'static str,
    period: &'static str,
}

/// An exact nextest filter paired with the timeout it must preserve.
#[derive(Clone, Copy)]
struct FilteredTimeoutExpectation {
    filter: &'static str,
    timeout: TimeoutExpectation,
}

const CARGO_BDD_TIMEOUT_EXPECTATION: FilteredTimeoutExpectation = FilteredTimeoutExpectation {
    filter: CARGO_BDD_FILTER,
    timeout: TimeoutExpectation {
        test_name: "cargo-bdd",
        period: "180s",
    },
};
const FEATURE_REBUILD_TIMEOUT_EXPECTATION: FilteredTimeoutExpectation =
    FilteredTimeoutExpectation {
        filter: FEATURE_REBUILD_FILTER,
        timeout: TimeoutExpectation {
            test_name: "feature-rebuild",
            period: "600s",
        },
    };
const PRELUDE_FIXTURE_TIMEOUT_EXPECTATION: FilteredTimeoutExpectation =
    FilteredTimeoutExpectation {
        filter: PRELUDE_FIXTURE_FILTER,
        timeout: TimeoutExpectation {
            test_name: "prelude-fixture",
            period: "600s",
        },
    };
const NESTED_CARGO_ENV_TIMEOUT_EXPECTATION: FilteredTimeoutExpectation =
    FilteredTimeoutExpectation {
        filter: NESTED_CARGO_ENV_FILTER,
        timeout: TimeoutExpectation {
            test_name: "nested-cargo-env",
            period: "180s",
        },
    };
const VARIANT_ADMISSION_TIMEOUT_EXPECTATION: FilteredTimeoutExpectation =
    FilteredTimeoutExpectation {
        filter: VARIANT_ADMISSION_FILTER,
        timeout: TimeoutExpectation {
            test_name: "variant-admission",
            period: "600s",
        },
    };
const TRYBUILD_TIMEOUT_EXPECTATION: TimeoutExpectation = TimeoutExpectation {
    test_name: "trybuild",
    period: "20m",
};

/// Each filtered override keeps its termination policy and group.
#[rstest]
#[case::cargo_bdd(CARGO_BDD_TIMEOUT_EXPECTATION)]
#[case::nested_cargo_env(NESTED_CARGO_ENV_TIMEOUT_EXPECTATION)]
#[case::variant_admission(VARIANT_ADMISSION_TIMEOUT_EXPECTATION)]
#[case::feature_rebuild(FEATURE_REBUILD_TIMEOUT_EXPECTATION)]
#[case::prelude_fixture(PRELUDE_FIXTURE_TIMEOUT_EXPECTATION)]
fn nextest_override_preserves_timeout_contract(
    #[case] expectation: FilteredTimeoutExpectation,
) -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    let overrides = default_overrides(&configuration)?;
    let override_value = override_for_exact_filter(overrides, expectation)?;
    assert_slow_timeout_contract(override_value, expectation.timeout)?;
    Ok(())
}

/// The trybuild override keeps its 20 m period, termination and group.
#[test]
fn trybuild_nextest_override_preserves_timeout_contract() -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    let overrides = default_overrides(&configuration)?;
    let candidates = trybuild_override_candidates(overrides);
    let binary_id_report = binary_id_report(overrides, &candidates);

    assert_eq!(
        candidates.len(),
        1,
        "expected exactly one trybuild nextest override, found {}. {binary_id_report}",
        candidates.len(),
    );

    let Some(trybuild_override) = candidates.first().and_then(|index| overrides.get(*index)) else {
        return Err(io::Error::other("expected one matching trybuild nextest override").into());
    };
    assert_eq!(
        binary_id_report,
        "missing binary IDs: <none>; duplicate binary IDs: <none>; unexpected binary IDs: <none>",
        "trybuild nextest override must identify exactly the expected binaries. {binary_id_report}",
    );

    let period = assert_slow_timeout_contract(trybuild_override, TRYBUILD_TIMEOUT_EXPECTATION)?;

    let global_timeout = default_global_timeout(&configuration)?;
    assert!(
        duration_seconds(global_timeout)? > duration_seconds(period)?,
        "the default profile's global timeout ({global_timeout}) must exceed the trybuild slow timeout ({period}); otherwise nextest kills the run before the test the budget exists for can finish, and raising the budget alone rescues nothing",
    );
    Ok(())
}

/// Find the single override whose filter matches exactly.
fn override_for_exact_filter(
    overrides: &[Value],
    expectation: FilteredTimeoutExpectation,
) -> Result<&Value, io::Error> {
    let matching = overrides
        .iter()
        .filter(|override_value| {
            override_value.get("filter").and_then(Value::as_str) == Some(expectation.filter)
        })
        .collect::<Vec<_>>();
    let [override_value] = matching.as_slice() else {
        return Err(io::Error::other(format!(
            "{} nextest override for {:?} must match exactly once; found {}",
            expectation.timeout.test_name,
            expectation.filter,
            matching.len()
        )));
    };
    Ok(*override_value)
}

/// Assert the slow-timeout period and termination settings of an override.
fn assert_slow_timeout_contract(
    override_value: &Value,
    expectation: TimeoutExpectation,
) -> Result<&str, io::Error> {
    let slow_timeout = override_value
        .get("slow-timeout")
        .and_then(Value::as_table)
        .ok_or_else(|| {
            io::Error::other(format!(
                "{} override must contain a slow-timeout table",
                expectation.test_name
            ))
        })?;
    let period = slow_timeout
        .get("period")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            io::Error::other(format!(
                "{} slow-timeout table must contain a period",
                expectation.test_name
            ))
        })?;
    assert_eq!(
        period, expectation.period,
        "{} override must use the expected slow-timeout period",
        expectation.test_name
    );
    assert_eq!(
        slow_timeout
            .get("terminate-after")
            .and_then(Value::as_integer),
        Some(1),
        "{} override must terminate after one slow-timeout period",
        expectation.test_name
    );
    assert_eq!(
        slow_timeout.get("grace-period").and_then(Value::as_str),
        Some("5s"),
        "{} override must retain its five-second grace period",
        expectation.test_name
    );
    assert_eq!(
        override_value.get("test-group").and_then(Value::as_str),
        Some("cargo-spawning"),
        "{} override must remain in the cargo-spawning group",
        expectation.test_name
    );
    Ok(period)
}

#[test]
fn nested_cargo_run_retains_cold_build_reserve() -> Result<(), Box<dyn Error>> {
    let configuration = nextest_configuration()?;
    // R-6 is a sizing scenario, not a sum of every test's maximum. The one
    // cold compile belongs to the preparation tests, so the compile-test
    // periods are hang detectors for a body that meets a warm graph and are
    // not added again here. Every period below is read from the parsed
    // configuration, so raising an override re-sizes the requirement instead
    // of leaving a hard-coded projection stale.
    let preparation_seconds =
        duration_seconds(slow_timeout_period_for(&configuration, PREPARATION_FILTER)?)?;
    let cli_seconds = duration_seconds(slow_timeout_period_for(&configuration, CARGO_BDD_FILTER)?)?;
    let support_seconds = duration_seconds(slow_timeout_period_for(
        &configuration,
        BINARY_TEST_SUPPORT_FILTER,
    )?)?;
    let rebuild_seconds = duration_seconds(slow_timeout_period_for(
        &configuration,
        FEATURE_REBUILD_FILTER,
    )?)?;
    let prelude_seconds = duration_seconds(slow_timeout_period_for(
        &configuration,
        PRELUDE_FIXTURE_FILTER,
    )?)?;
    let reference_lane_seconds = preparation_seconds
        + cli_seconds
        + support_seconds
        + REBUILD_SCENARIO_TESTS * rebuild_seconds
        + prelude_seconds;
    let required = reference_lane_seconds
        + COLD_INVOCATIONS * ADDITIONAL_SECONDS_PER_COLD_INVOCATION
        + MINIMUM_RESERVE_SECONDS;
    let actual = duration_seconds(default_global_timeout(&configuration)?)?;
    assert!(
        actual >= required,
        "nested Cargo needs {required}s including cold-build drift and reserve, got {actual}s",
    );
    assert!(
        actual > preparation_seconds,
        "the run-level ceiling ({actual}s) must outlast the one cold compile it contains \
         ({preparation_seconds}s), or the preparation test is killed before its assertions run",
    );
    assert_eq!(
        test_group_max_threads(&configuration, "cargo-spawning")?,
        1,
        "nested Cargo builds must remain serialized to avoid competing for compiler resources",
    );
    Ok(())
}

/// Return the slow-timeout period of the single override matching `filter`.
fn slow_timeout_period_for<'a>(
    configuration: &'a Value,
    filter: &str,
) -> Result<&'a str, io::Error> {
    let matching = default_overrides(configuration)?
        .iter()
        .filter(|override_value| {
            override_value.get("filter").and_then(Value::as_str) == Some(filter)
        })
        .collect::<Vec<_>>();
    let [override_value] = matching.as_slice() else {
        return Err(io::Error::other(format!(
            "expected exactly one nextest override for filter {filter:?}, found {}",
            matching.len()
        )));
    };
    override_value
        .get("slow-timeout")
        .and_then(Value::as_table)
        .and_then(|slow_timeout| slow_timeout.get("period"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            io::Error::other(format!("{filter} override must name a slow-timeout period"))
        })
}
