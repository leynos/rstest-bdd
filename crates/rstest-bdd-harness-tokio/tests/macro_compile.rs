//! Compile-time tests for Tokio harness macro integration.
//!
//! These tests live with the Tokio harness crate so the core `rstest-bdd`
//! package can be published without resolving Tokio harness dev-dependencies.

use std::path::PathBuf;

use rstest_bdd_harness::{
    macrotest_support::{
        assert_snapshot_contains,
        assert_snapshot_omits,
        snapshot_refresh_is_enabled,
    },
    trybuild_staging::copy_file,
};
use serial_test::serial;

// Preparation of the trybuild build tree, in its own file so the timed
// assertions and their setup stay separately readable.
#[path = "macro_compile/preparation.rs"]
mod preparation;

fn crate_root() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")) }

fn fixture_path(relative: &str) -> PathBuf { crate_root().join(relative) }

#[test]
#[serial]
fn tokio_macro_fixtures_compile() -> Result<(), Box<dyn std::error::Error>> {
    // Under nextest a missing or stale preparation stamp fails here with the
    // command that prepares it, rather than making this deadline pay for a
    // cold dependency build; under plain `cargo test` the gate prepares
    // lazily under its own lock.
    preparation::tree().ensure_prepared(preparation::prepare)?;
    stage_trybuild_support_files()?;
    let tests = trybuild::TestCases::new();
    for case in [
        "tests/fixtures_macros/scenario_attributes_tokio.rs",
        "tests/fixtures_macros/scenario_attributes_tokio_sync.rs",
        "tests/fixtures_macros/scenario_attributes_tokio_dedup.rs",
        "tests/fixtures_macros/scenario_harness_tokio_default.rs",
        "tests/fixtures_macros/scenario_harness_tokio_override_default.rs",
        "tests/fixtures_macros/scenario_custom_tokio_harness_name.rs",
        "tests/fixtures_macros/scenarios_attributes_tokio.rs",
        "tests/fixtures_macros/scenarios_harness_tokio_default.rs",
        "tests/fixtures_macros/policy_opt_out.rs",
        "tests/fixtures_macros/rstest_async_test_attr_accepted_canary.rs",
        "tests/fixtures_macros/policy_e002_empty_expansion.rs",
    ] {
        tests.pass(case);
    }
    for case in [
        "tests/fixtures_macros/scenario_default_policy_async_no_harness_rejected.rs",
        "tests/fixtures_macros/scenario_harness_tokio_async_rejected.rs",
        "tests/fixtures_macros/scenarios_policy_e002_runtime_alias_with_harness.rs",
        "tests/fixtures_macros/rstest_async_requires_test_attr_canary.rs",
    ] {
        tests.compile_fail(case);
    }
    compile_fail_stable_fallback_warnings(&tests);
    compile_fail_runtime_deprecation_warning(&tests);
    Ok(())
}

#[rustversion::not(nightly)]
fn compile_fail_stable_fallback_warnings(tests: &trybuild::TestCases) {
    for case in [
        "tests/fixtures_macros/scenario_attributes_alias_fallback_warning.rs",
        "tests/fixtures_macros/scenario_harness_alias_fallback_warning.rs",
        "tests/fixtures_macros/scenarios_attributes_alias_fallback_warning.rs",
        "tests/fixtures_macros/scenarios_multi_scenario_alias_fallback_warning.rs",
        "tests/fixtures_macros/scenarios_combined_alias_fallback_warning.rs",
        "tests/fixtures_macros/policy_w001_noncanonical.rs",
    ] {
        tests.compile_fail(case);
    }
}

#[rustversion::nightly]
fn compile_fail_stable_fallback_warnings(_: &trybuild::TestCases) {}

#[rustversion::nightly]
fn compile_fail_runtime_deprecation_warning(tests: &trybuild::TestCases) {
    tests.compile_fail("tests/fixtures_macros/nightly_runtime_deprecation_warning.rs");
}

#[rustversion::not(nightly)]
fn compile_fail_runtime_deprecation_warning(tests: &trybuild::TestCases) {
    tests.compile_fail("tests/fixtures_macros/scenarios_runtime_alias_deprecated.rs");
}

#[rustversion::nightly]
#[test]
#[serial]
fn nightly_fallback_emits_one_proc_macro_warning() -> Result<(), Box<dyn std::error::Error>> {
    // Same tree, same gate: a filtered nightly run that selects only this case
    // must not compile the dependency graph inside its own deadline either.
    preparation::tree().ensure_prepared(preparation::prepare)?;
    stage_trybuild_support_files()?;
    let tests = trybuild::TestCases::new();
    tests.compile_fail("tests/fixtures_macros/nightly_registry_empty_warning.rs");
    tests.compile_fail("tests/fixtures_macros/nightly_adapter_fallback_warning.rs");
    tests.compile_fail("tests/fixtures_macros/nightly_multi_scenario_alias_fallback_warning.rs");
    tests.compile_fail(
        "tests/fixtures_macros/nightly_policy_warning_suppressed_by_fixture_error.rs",
    );
    Ok(())
}
#[test]
fn tokio_macro_expansions_match_snapshots() {
    // A spawn failure is reported rather than read as an unavailable command,
    // so an opt-in refresh run cannot silently skip its comparisons.
    let enabled =
        snapshot_refresh_is_enabled().expect("probe whether `cargo expand --version` is available");
    if !enabled {
        return;
    }
    for fixture in [
        "tests/fixtures_macros/scenario_harness_tokio_default.rs",
        "tests/fixtures_macros/scenario_harness_tokio_override_default.rs",
        "tests/fixtures_macros/scenarios_harness_tokio_default.rs",
        "tests/fixtures_macros/scenarios_attributes_tokio.rs",
    ] {
        macrotest::expand_without_refresh(fixture);
    }
}

#[test]
fn tokio_snapshots_encode_attribute_boundaries() {
    for relative in [
        "tests/fixtures_macros/scenario_harness_tokio_default.expanded.rs",
        "tests/fixtures_macros/scenario_harness_tokio_override_default.expanded.rs",
        "tests/fixtures_macros/scenarios_harness_tokio_default.expanded.rs",
    ] {
        let path = fixture_path(relative);
        assert_snapshot_contains(&path, &["#[rstest::rstest]", "HarnessAdapter>::run"]);
        assert_snapshot_omits(&path, "tokio::test");
    }
    assert_snapshot_contains(
        &fixture_path("tests/fixtures_macros/scenarios_attributes_tokio.expanded.rs"),
        &["#[tokio::test", "async fn"],
    );
}

fn stage_trybuild_support_files() -> Result<(), Box<dyn std::error::Error>> {
    let crate_root = crate_root();
    let trybuild_root = tokio_trybuild_crate_root()?;
    copy_file(
        &crate_root.join("tests/fixtures_macros/basic.feature"),
        &trybuild_root.join("basic.feature"),
    )?;
    copy_file(
        &crate_root.join("tests/fixtures_macros/scenarios_harness_tokio_default.feature"),
        &trybuild_root.join("scenarios_harness_tokio_default.feature"),
    )?;
    copy_file(
        &crate_root.join("tests/fixtures_macros/scenarios_multi_fallback.feature"),
        &trybuild_root.join("scenarios_multi_fallback.feature"),
    )?;
    copy_file(
        &crate_root.join("tests/fixtures_macros/empty_policy_e002.feature"),
        &trybuild_root.join("empty_policy_e002.feature"),
    )?;
    Ok(())
}

fn tokio_trybuild_crate_root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    preparation::generated_crate_root()
}
