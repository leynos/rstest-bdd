//! Compile-time tests for GPUI harness macro integration.
//!
//! These tests live with the GPUI harness crate so the core `rstest-bdd`
//! package can be published without resolving GPUI-specific dev-dependencies.
#![cfg(feature = "native-gpui-tests")]

use std::{fs, path::PathBuf};

use rstest_bdd_harness::{
    macrotest_support::{
        assert_snapshot_contains,
        assert_snapshot_omits,
        snapshot_refresh_is_enabled,
    },
    trybuild_staging::{copy_dir_tree, copy_file},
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
fn gpui_macro_fixtures_compile() -> Result<(), Box<dyn std::error::Error>> {
    // Under nextest a missing or stale preparation stamp fails here with the
    // command that prepares it, rather than making this deadline pay for a
    // cold dependency build; under plain `cargo test` the gate prepares
    // lazily under its own lock.
    preparation::tree().ensure_prepared(preparation::prepare)?;
    stage_trybuild_support_files()?;
    let tests = trybuild::TestCases::new();
    for case in [
        "tests/fixtures_macros/gpui_test_context_hooks.rs",
        "tests/fixtures_macros/scenario_attributes_gpui.rs",
        "tests/fixtures_macros/scenario_attributes_gpui_absolute.rs",
        "tests/fixtures_macros/scenario_fallible_non_debug.rs",
        "tests/fixtures_macros/scenario_fallible_outline_non_debug.rs",
        "tests/fixtures_macros/scenario_harness_gpui_default.rs",
        "tests/fixtures_macros/scenario_harness_gpui_override_default.rs",
        "tests/fixtures_macros/scenarios_attributes_gpui.rs",
        "tests/fixtures_macros/scenarios_harness_gpui_default.rs",
        "tests/fixtures_macros/scenarios_harness_gpui_override_default.rs",
    ] {
        tests.pass(case);
    }
    tests.compile_fail("tests/fixtures_macros/gpui_test_generic_rejected.rs");
    tests.compile_fail("tests/fixtures_macros/scenario_harness_gpui_sync_rejected.rs");
    compile_fail_stable_fallback_warning(&tests);
    Ok(())
}

#[rustversion::not(nightly)]
fn compile_fail_stable_fallback_warning(tests: &trybuild::TestCases) {
    tests.compile_fail("tests/fixtures_macros/scenario_harness_gpui_alias_fallback_warning.rs");
    tests.compile_fail("tests/fixtures_macros/policy_w002_missing_policy.rs");
    tests.compile_fail("tests/fixtures_macros/policy_w003_conflicting_frameworks.rs");
}

#[rustversion::nightly]
fn compile_fail_stable_fallback_warning(_: &trybuild::TestCases) {}

#[rustversion::nightly]
#[test]
#[serial]
fn nightly_gpui_fallback_emits_one_proc_macro_warning() -> Result<(), Box<dyn std::error::Error>> {
    // Same tree, same gate: a filtered nightly run that selects only this case
    // must not compile the dependency graph inside its own deadline either.
    preparation::tree().ensure_prepared(preparation::prepare)?;
    stage_trybuild_support_files()?;
    let tests = trybuild::TestCases::new();
    tests.compile_fail("tests/fixtures_macros/nightly_gpui_adapter_fallback_warning.rs");
    tests.compile_fail("tests/fixtures_macros/nightly_policy_w003_warning.rs");
    tests.compile_fail("tests/fixtures_macros/nightly_scenarios_error_suppresses_warning.rs");
    Ok(())
}

#[test]
fn gpui_macro_expansions_match_snapshots() {
    // A spawn failure is reported rather than read as an unavailable command,
    // so an opt-in refresh run cannot silently skip its comparisons.
    let enabled =
        snapshot_refresh_is_enabled().expect("probe whether `cargo expand --version` is available");
    if !enabled {
        return;
    }
    for fixture in [
        "tests/fixtures_macros/scenario_harness_gpui_default.rs",
        "tests/fixtures_macros/scenario_harness_gpui_override_default.rs",
        "tests/fixtures_macros/scenarios_harness_gpui_default.rs",
        "tests/fixtures_macros/scenarios_harness_gpui_override_default.rs",
    ] {
        macrotest::expand_without_refresh(fixture);
    }
}

#[test]
fn gpui_snapshots_encode_attribute_boundaries() {
    for relative in [
        "tests/fixtures_macros/scenario_harness_gpui_default.expanded.rs",
        "tests/fixtures_macros/scenario_harness_gpui_override_default.expanded.rs",
        "tests/fixtures_macros/scenarios_harness_gpui_default.expanded.rs",
        "tests/fixtures_macros/scenarios_harness_gpui_override_default.expanded.rs",
    ] {
        let path = fixture_path(relative);
        assert_snapshot_contains(&path, &["#[rstest::rstest]", "HarnessAdapter>::run"]);
        assert_snapshot_omits(&path, "gpui::test");
    }
}

fn stage_trybuild_support_files() -> Result<(), Box<dyn std::error::Error>> {
    let crate_root = crate_root();
    let trybuild_root = gpui_trybuild_crate_root()?;
    copy_file(
        &crate_root.join("tests/fixtures_macros/basic.feature"),
        &trybuild_root.join("basic.feature"),
    )?;
    copy_file(
        &crate_root.join("tests/fixtures_macros/fallible_outline.feature"),
        &trybuild_root.join("fallible_outline.feature"),
    )?;
    fs::create_dir_all(trybuild_root.join("tests/features"))?;
    copy_dir_tree(
        &crate_root.join("tests/features/auto"),
        &trybuild_root.join("tests/features/auto"),
    )?;
    Ok(())
}

fn gpui_trybuild_crate_root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    preparation::generated_crate_root()
}
