//! Compile-time tests for Tokio harness macro integration.
//!
//! These tests live with the Tokio harness crate so the core `rstest-bdd`
//! package can be published without resolving Tokio harness dev-dependencies.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs::Dir};
use rstest_bdd_harness::{
    macrotest_support::{
        assert_snapshot_contains,
        assert_snapshot_omits,
        snapshot_refresh_is_enabled,
    },
    nested_cargo,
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

/// Generated scenarios that must type-check in test mode.
///
/// `trybuild` builds fixtures as binaries, and `rstest` emits `#[test]`
/// functions. A binary build does not type-check a `#[test]` body, so a
/// scenario fixture needs an integration-test target to prove the generated
/// code compiles. These sources use the prepared trybuild crate as their
/// dependency graph.
const TEST_MODE_POSITIVE: &str = r#"//! Generated scenarios that must type-check in test mode.
//!
//! Each case proves the macro's generated `#[test]` body compiles under a
//! harness that awaits the scenario body, including a third-party harness.

use std::task::{Context, Poll, Waker};

use rstest_bdd_harness::{
    HarnessAdapter, HarnessResult, RunMode, ScenarioRunRequest, ScenarioRunner,
};
use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[derive(Debug)]
struct ScenarioFailure;

fn may_fail() -> Result<(), ScenarioFailure> { Ok(()) }

#[scenario(path = "basic.feature", harness = rstest_bdd_harness_tokio::TokioHarness)]
fn infallible_return_under_the_tokio_harness() { return; }

#[scenario(path = "basic.feature", harness = rstest_bdd_harness::StdHarness)]
fn infallible_return_under_the_standard_harness() { return; }

#[scenario(path = "basic.feature", harness = rstest_bdd_harness_tokio::TokioHarness)]
fn fallible_result_under_the_tokio_harness() -> Result<(), ScenarioFailure> {
    may_fail()?;
    Ok(())
}

#[scenario(path = "basic.feature", harness = rstest_bdd_harness::StdHarness)]
fn fallible_result_under_the_standard_harness() -> Result<(), ScenarioFailure> {
    may_fail()?;
    Ok(())
}

#[derive(Default)]
struct AwaitingHarness;

impl HarnessAdapter for AwaitingHarness {
    type Context = ();

    fn run<T>(&self, request: ScenarioRunRequest<'_, (), T>) -> HarnessResult<T> {
        let mut future = std::pin::pin!(request.run_async(()));
        let mut context = Context::from_waker(Waker::noop());
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => Ok(value),
            Poll::Pending => panic!("the generated body should not suspend here"),
        }
    }
}

#[scenario(path = "basic.feature", harness = AwaitingHarness)]
fn with_a_third_party_awaiting_harness() {}

#[test]
fn third_party_runner_surface_is_public() {
    let _runner =
        ScenarioRunner::new_async(|(): (), mode: RunMode| async move { mode.is_async() });
}
"#;

/// Generated scenario whose user block must be rejected in test mode.
const TEST_MODE_AWAIT_REJECTED: &str = r#"//! Generated scenario whose synchronous body must reject `.await`.
//!
//! The rejection proves the compile-time contract that a harness calling
//! `request.run` runs the scenario body synchronously.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(path = "basic.feature", harness = rstest_bdd_harness_tokio::TokioHarness)]
fn awaits_inside_a_synchronous_scenario_body() {
    std::future::ready(()).await;
}
"#;

/// Wall-clock bound for one timed test-mode check.
///
/// A check over a graph the preparation warmed finishes in seconds; this
/// turns a hang, or a cold build that still escaped preparation, into a named
/// failure with the captured output rather than a runner timeout.
const CHECK_TIMEOUT: Duration = Duration::from_secs(300);

/// Compile *source* as an integration test target of the prepared crate.
fn run_generated_test(
    root: &Path,
    name: &str,
    source: &str,
    timeout: Duration,
) -> Result<nested_cargo::ProcessCapture, Box<dyn std::error::Error>> {
    // Create and remove the generated source through a capability on the
    // prepared crate's directory, so this test writes only inside the tree
    // `trybuild` owns. The relative source path is a UTF-8 value.
    let crate_dir = Dir::open_ambient_dir(root, ambient_authority())?;
    crate_dir.create_dir_all("tests")?;
    let source_path = Utf8PathBuf::from(format!("tests/{name}.rs"));
    crate_dir.write(&source_path, source)?;
    // Build into the sibling target the family's stamp vouches for. It is
    // outside the shared trybuild tree, so writing check-mode units there
    // would invalidate a sibling family's stamp; it is also outside the
    // workspace target, so the nested-rebuild suite's `cargo clean -p` cannot
    // evict it. The preparation compiles both sources here, and the stamp
    // records the target's outputs, so an eviction refuses admission and the
    // preparation rebuilds rather than the timed assertion paying for a cold
    // graph.
    let target_dir = preparation::check_target_root()?;
    let mut command = Command::new(env!("CARGO"));
    // The filtered environment drops `CARGO_MAKEFLAGS`, whose jobserver a
    // nested process cannot open, and the outer crate's `CARGO_PKG_*` values.
    let environment =
        nested_cargo::env_for_directory(&target_dir, nested_cargo::ProfileDestination::Caller)?;
    environment.apply_to(&mut command);
    command
        .current_dir(root)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("CARGO_NET_OFFLINE", "true")
        // `check --test` type-checks the generated `#[test]` bodies without
        // building the package's compile-fail fixture bins.
        .args(["check", "--offline", "--locked", "--test", name]);
    let result = nested_cargo::run_bounded_capture(&mut command, timeout, usize::MAX);
    let cleanup = crate_dir.remove_file(&source_path);
    match result {
        Ok(output) => {
            cleanup?;
            Ok(output)
        }
        Err(error) => {
            // Keep the build error as the reported failure; the copied source
            // is best-effort cleanup in this path.
            let _ = cleanup;
            Err(error.into())
        }
    }
}

/// Compile both generated scenarios in test mode and check the outcomes.
///
/// The preparation calls this to warm the check's target, which this family's
/// stamp also records, and to fail early when the generated crate's test-mode
/// graph is unusable; it passes its own longer command bound because that
/// build may be cold. The timed test calls it again for the same assertions
/// with [`CHECK_TIMEOUT`], which a warm graph meets comfortably.
fn compile_generated_test_mode(
    root: &Path,
    timeout: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let positive = run_generated_test(
        root,
        "generated_harness_blocks",
        TEST_MODE_POSITIVE,
        timeout,
    )?;
    let positive_stderr = String::from_utf8_lossy(positive.stderr().bytes());
    if !positive.child().succeeded() {
        return Err(std::io::Error::other(format!(
            "the positive harness scenarios must compile in test mode ({}): {positive_stderr}",
            positive.stderr().terminal_description(),
        ))
        .into());
    }

    let negative = run_generated_test(
        root,
        "generated_harness_await",
        TEST_MODE_AWAIT_REJECTED,
        timeout,
    )?;
    let negative_stderr = String::from_utf8_lossy(negative.stderr().bytes());
    if negative.child().succeeded() {
        return Err(std::io::Error::other(format!(
            "a synchronous harness body must reject `.await` in test mode: {negative_stderr}"
        ))
        .into());
    }
    if !negative_stderr.contains("E0728") {
        return Err(std::io::Error::other(format!(
            "the rejection must be E0728: {negative_stderr}"
        ))
        .into());
    }
    if !negative_stderr.contains("await` is only allowed inside `async` functions and blocks") {
        return Err(std::io::Error::other(format!(
            "the rejection must name the async requirement: {negative_stderr}"
        ))
        .into());
    }
    Ok(())
}

#[test]
#[serial]
fn generated_harness_scenarios_type_check_in_test_mode() -> Result<(), Box<dyn std::error::Error>> {
    preparation::tree().ensure_prepared(preparation::prepare)?;
    stage_trybuild_support_files()?;
    let root = preparation::generated_crate_root()?;
    compile_generated_test_mode(&root, CHECK_TIMEOUT)
}
