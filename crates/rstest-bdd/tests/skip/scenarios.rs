//! Skip fixtures, steps, and scenario declarations.

use std::cell::Cell;

use rstest::fixture;
use rstest_bdd as bdd;
use rstest_bdd_macros::{given, scenario, then};
use serial_test::serial;

thread_local! {
    /// Whether the matrix steps should skip on the current thread.
    static MATRIX_MARKER: Cell<bool> = const { Cell::new(false) };
}

/// Enables the matrix steps for the current thread and restores it on drop.
///
/// The marker is thread-local so a serialized direct-call test can exercise
/// the skipping steps without making the generated tests on other threads
/// apply a skip policy during ordinary discovery.
pub(super) struct MatrixMarkerGuard {
    /// Marker state before this guard was created.
    previous: bool,
}

impl MatrixMarkerGuard {
    /// Enable the marker on the current thread.
    pub(super) fn enable() -> Self {
        let previous = MATRIX_MARKER.with(|marker| marker.replace(true));
        Self { previous }
    }
}

impl Drop for MatrixMarkerGuard {
    fn drop(&mut self) { MATRIX_MARKER.with(|marker| marker.set(self.previous)); }
}

/// Whether the skipping steps should run on this process or thread.
fn matrix_enabled() -> bool {
    super::row_tag_child_matrix::is_child_env() || MATRIX_MARKER.with(Cell::get)
}

#[must_use]
pub struct FailOnSkippedGuard {
    /// Enables the matrix steps for the guard's thread.
    _marker: MatrixMarkerGuard,
}

impl FailOnSkippedGuard {
    pub(super) fn enable() -> Self {
        bdd::config::set_fail_on_skipped(true);
        Self {
            _marker: MatrixMarkerGuard::enable(),
        }
    }

    pub(super) fn disable() -> Self {
        bdd::config::set_fail_on_skipped(false);
        Self {
            _marker: MatrixMarkerGuard::enable(),
        }
    }
}

impl Drop for FailOnSkippedGuard {
    // Clearing the override re-exposes the RSTEST_BDD_FAIL_ON_SKIPPED variable.
    // Tests using this guard must be marked #[serial(skip_reporting)] to avoid races.
    fn drop(&mut self) { bdd::config::clear_fail_on_skipped_override(); }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn fail_on_enabled() -> FailOnSkippedGuard { FailOnSkippedGuard::enable() }

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn fail_on_disabled() -> FailOnSkippedGuard { FailOnSkippedGuard::disable() }

pub(super) fn assert_feature_path_suffix(actual: &str, expected_suffix: &str) {
    use std::path::Path;
    let actual_path = Path::new(actual);
    let expected = Path::new(expected_suffix);
    assert!(
        actual_path.ends_with(expected),
        "feature path should reference {expected_suffix}",
    );
}

#[given("a scenario will be skipped")]
fn skip_scenario() {
    if !matrix_enabled() {
        return;
    }
    bdd::skip!("skip requested for coverage");
}

#[given("the {provider} integration is unavailable")]
fn unavailable_integration(provider: String) {
    if !matrix_enabled() {
        return;
    }
    let message = format!("{provider} integration is unavailable");
    drop(provider);
    bdd::skip!(message);
}

#[given("a scenario will skip without a message")]
fn skip_scenario_without_message() {
    if !matrix_enabled() {
        return;
    }
    bdd::skip!();
}

#[given("a scenario completes successfully")]
fn scenario_completes_successfully() {}

#[given("a precondition gate is closed")]
fn precondition_gate_is_closed() -> Result<(), String> {
    Err("precondition gate closed".to_owned())
}

#[given("a step returns a skip")]
fn step_returns_a_skip() -> rstest_bdd::StepResult<()> {
    rstest_bdd::skipped("step returned a skip")
}

#[then("a trailing step executes")]
fn trailing_step_should_not_run() {
    if !matrix_enabled() {
        return;
    }
    panic!("trailing step should not execute after a skip request");
}

#[scenario(path = "tests/features/skip.feature", name = "disallowed skip")]
#[serial(skip_reporting)]
#[should_panic(expected = "Scenario skipped with fail_on_skipped enabled")]
pub fn disallowed_skip(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
    unreachable!("scenario should have failed before executing the body");
}

#[scenario(path = "tests/features/skip.feature", name = "allowed skip")]
#[serial(skip_reporting)]
pub fn allowed_skip(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
    panic!("scenario body should not execute when skip is allowed");
}

#[scenario(
    path = "tests/features/skip.feature",
    name = "allowed skip without message"
)]
#[serial(skip_reporting)]
pub fn allowed_skip_without_message(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
    panic!("scenario body should not execute when skip is allowed without a message");
}

#[scenario(path = "tests/features/skip.feature", name = "skip without fail flag")]
#[serial(skip_reporting)]
fn skip_without_flag(fail_on_disabled: FailOnSkippedGuard) {
    let _ = &fail_on_disabled;
    panic!("scenario body should not execute when fail_on_skipped is disabled");
}

#[scenario(
    path = "tests/features/skip.feature",
    name = "skip prevents trailing steps"
)]
#[serial(skip_reporting)]
fn skip_prevents_trailing_steps(fail_on_disabled: FailOnSkippedGuard) {
    let _ = &fail_on_disabled;
    panic!("scenario body should not execute when earlier steps skip");
}

#[scenario(
    path = "tests/features/skip_allowance/feature_tag.feature",
    name = "inherits feature tag"
)]
#[serial(skip_reporting)]
fn feature_tag_allows_skip(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
    panic!("scenario body should not execute when feature-level tags allow skipping");
}

/// Bind the two-block outline so each generated case can be invoked directly.
///
/// Direct calls keep the fail-on-skipped matrix deterministic: the collector
/// module controls the process policy and observes the recorded status and
/// tags for one row at a time.
#[scenario(path = "tests/features/skip_allowance/row_tags.feature")]
#[serial(skip_reporting)]
fn row_tags_all(provider: &'static str) { let _ = provider; }

/// Bind only the `@allow_skipped` Examples block.
#[scenario(
    path = "tests/features/skip_allowance/row_tags.feature",
    tags = "@optional"
)]
#[serial(skip_reporting)]
fn row_tags_optional(provider: &'static str) { let _ = provider; }

/// Bind only the block without `@allow_skipped`.
#[scenario(
    path = "tests/features/skip_allowance/row_tags.feature",
    tags = "@required"
)]
#[serial(skip_reporting)]
fn row_tags_required(provider: &'static str) { let _ = provider; }

/// Bind an outline whose steps contain no placeholders.
#[scenario(path = "tests/features/skip_allowance/row_tags_no_placeholders.feature")]
#[serial(skip_reporting)]
fn row_tags_no_placeholders(provider: &'static str) { let _ = provider; }

/// Filter the placeholder-free outline to its `@allow_skipped` block.
#[scenario(
    path = "tests/features/skip_allowance/row_tags_no_placeholders.feature",
    tags = "@optional"
)]
#[serial(skip_reporting)]
fn row_tags_no_placeholders_optional(provider: &'static str) { let _ = provider; }

/// Filter the placeholder-free outline to the block without skip permission.
#[scenario(
    path = "tests/features/skip_allowance/row_tags_no_placeholders.feature",
    tags = "@required"
)]
#[serial(skip_reporting)]
fn row_tags_no_placeholders_required(provider: &'static str) { let _ = provider; }

#[scenario(path = "tests/features/reporting.feature", name = "scenario passes")]
#[serial(skip_reporting)]
pub fn scenario_passes_without_skip() {}

#[scenario(
    path = "tests/features/skip_precondition.feature",
    name = "precondition skip fails when disallowed",
    skip_unless = precondition_gate_is_closed
)]
#[serial(skip_reporting)]
#[should_panic(expected = "Scenario skipped with fail_on_skipped enabled")]
pub fn precondition_skip_disallowed(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
    unreachable!("scenario body should not run after a precondition skip");
}

#[scenario(
    path = "tests/features/skip_precondition.feature",
    name = "precondition skip is allowed",
    skip_unless = precondition_gate_is_closed
)]
#[serial(skip_reporting)]
pub fn precondition_skip_allowed(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
    panic!("scenario body should not run after a precondition skip");
}

#[scenario(
    path = "tests/features/skip_precondition.feature",
    name = "returned skip fails when disallowed"
)]
#[serial(skip_reporting)]
#[should_panic(expected = "Scenario skipped with fail_on_skipped enabled")]
pub fn returned_skip_disallowed(fail_on_enabled: FailOnSkippedGuard) { let _ = &fail_on_enabled; }

#[path = "scenarios/collector.rs"]
mod collector;
#[cfg(feature = "diagnostics")]
#[path = "scenarios/json.rs"]
mod json;
#[cfg(feature = "diagnostics")]
#[path = "scenarios/junit.rs"]
mod junit;
