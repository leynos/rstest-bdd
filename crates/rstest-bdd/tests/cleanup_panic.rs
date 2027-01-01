//! A retained override whose destructor panics fails the generated test.
//!
//! Before the parser-neutral cutover, generated tests kept step-returned
//! overrides in their `StepContext` until the test function ended, so a
//! panicking override destructor unwound out of the test. These tests pin that
//! behaviour through `#[scenario]` (plain and harness-driven) and through
//! `scenarios!`, and check that a scenario already failing keeps its own
//! failure instead of aborting on the destructor panic.

use std::panic::{AssertUnwindSafe, catch_unwind};

use rstest::fixture;
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use rstest_bdd_macros::{given, scenario, scenarios, then, when};

/// The message the panicking override destructor raises.
const PANIC_MESSAGE: &str = "panicking retained override destructor";

/// The marker that arms the `scenarios!` child-process probe.
const CHILD_MARKER: &str = "RSTEST_BDD_CLEANUP_PANIC_CHILD";

/// A fixture value and a step-returned override of the same type.
///
/// The type is unique in this test binary so `insert_value` records the
/// override rather than treating it as ambiguous.
#[derive(Debug)]
struct PanicProbe {
    /// Whether this value's destructor panics.
    panics: bool,
}

impl Drop for PanicProbe {
    fn drop(&mut self) {
        assert!(!self.panics, "{PANIC_MESSAGE}");
    }
}

/// The `#[scenario]` fixture whose value the step overrides.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn panic_probe() -> PanicProbe { PanicProbe { panics: false } }

/// Clear the panic cleanup log at the start of each scenario.
#[given("the panic cleanup log is empty")]
fn the_panic_cleanup_log_is_empty() {}

/// Return a retained override whose destructor panics.
#[when("a step returns a panicking override")]
fn a_step_returns_a_panicking_override(panic_probe: &PanicProbe) -> PanicProbe {
    let _ = panic_probe;
    PanicProbe { panics: true }
}

/// The scenario body runs after the override is recorded.
#[then("the panic cleanup body runs")]
fn the_panic_cleanup_body_runs() {}

/// Fail the scenario while a panicking override is retained.
#[when("the panic cleanup step fails")]
fn the_panic_cleanup_step_fails() -> Result<(), &'static str> {
    Err("the panic cleanup step failed")
}

/// A generated `#[scenario]` test whose retained override panics on drop.
#[scenario(
    path = "tests/features/cleanup_panic.feature",
    name = "A panicking override destructor fails the generated test"
)]
#[ignore = "exercised by the destructor-panic tests"]
fn cleanup_panic_scenario(panic_probe: PanicProbe) { let _ = panic_probe; }

/// A harness that runs the scenario body on the calling thread.
#[derive(Default)]
struct PanicHarness;

impl HarnessAdapter for PanicHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        Ok(request.run_without_context())
    }
}

/// The harness-driven `#[scenario]` path keeps the panic propagation.
#[scenario(
    path = "tests/features/cleanup_panic.feature",
    name = "A panicking override destructor fails the generated test",
    harness = PanicHarness
)]
#[ignore = "exercised by the destructor-panic tests"]
fn cleanup_panic_harness_scenario(panic_probe: PanicProbe) { let _ = panic_probe; }

/// A failing `#[scenario]` test whose retained override panics on drop.
#[scenario(
    path = "tests/features/cleanup_panic.feature",
    name = "A failing scenario with a panicking override keeps the step failure"
)]
#[ignore = "exercised by the destructor-panic tests"]
fn cleanup_panic_failing_scenario(panic_probe: PanicProbe) { let _ = panic_probe; }

/// Assert a caught panic payload carries `needle`.
fn assert_panic_message(payload: &(dyn std::any::Any + Send), needle: &str) {
    let message = rstest_bdd::panic_message(payload);
    assert!(
        message.contains(needle),
        "the caught panic must contain `{needle}`; got: {message}",
    );
}

/// A `#[scenario]` test with a panicking retained override fails with its panic.
#[test]
fn a_panicking_retained_override_fails_the_scenario_test() {
    let escaped = catch_unwind(AssertUnwindSafe(cleanup_panic_scenario));
    let payload = escaped
        .expect_err("the generated #[scenario] test must propagate the override destructor panic");
    assert_panic_message(payload.as_ref(), PANIC_MESSAGE);
}

/// The harness-driven `#[scenario]` path propagates the destructor panic too.
#[test]
fn a_panicking_retained_override_fails_a_harness_scenario_test() {
    let escaped = catch_unwind(AssertUnwindSafe(cleanup_panic_harness_scenario));
    let payload = escaped.expect_err(
        "the harness-driven #[scenario] test must propagate the override destructor panic",
    );
    assert_panic_message(payload.as_ref(), PANIC_MESSAGE);
}

/// A scenario already failing keeps its step failure, not the destructor panic.
///
/// The pre-migration raw map drop would have panicked while the step failure
/// unwound, aborting the process. Cleanup logs the destructor panic instead of
/// resuming it during an unwind, so the original failure still reaches the
/// test harness.
#[test]
fn a_failing_scenario_keeps_its_step_failure_when_an_override_destructor_panics() {
    let escaped = catch_unwind(AssertUnwindSafe(cleanup_panic_failing_scenario));
    let payload = escaped.expect_err("the failing scenario must still fail the test");
    assert_panic_message(payload.as_ref(), "the panic cleanup step failed");
}

/// A fixture value and a step-returned override for the `scenarios!` probe.
#[derive(Debug)]
struct ChildPanicProbe {
    /// Whether this value's destructor panics.
    panics: bool,
}

impl Drop for ChildPanicProbe {
    fn drop(&mut self) {
        assert!(!self.panics, "{PANIC_MESSAGE}");
    }
}

/// The `scenarios!` fixture whose value the child step overrides.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn child_probe() -> ChildPanicProbe { ChildPanicProbe { panics: false } }

/// Clear the child cleanup log at the start of each scenario.
#[given("the child cleanup log is empty")]
fn the_child_cleanup_log_is_empty() {}

/// Return an override that panics only in the armed child process.
#[when("a step returns a child cleanup probe")]
fn a_step_returns_a_child_cleanup_probe(child_probe: &ChildPanicProbe) -> ChildPanicProbe {
    let _ = child_probe;
    ChildPanicProbe {
        panics: std::env::var_os(CHILD_MARKER).is_some(),
    }
}

/// The child scenario body runs after the override is recorded.
#[then("the child cleanup body runs")]
fn the_child_cleanup_body_runs() {}

// The `scenarios!` frontend keeps the fixture binding alive until the end.
scenarios!(
    "tests/features/cleanup_panic_child",
    fixtures = [child_probe: ChildPanicProbe],
);

/// The `scenarios!` generated test fails when its retained override panics.
///
/// The generated test runs quietly in the ordinary suite, so the panic is armed
/// only in a child copy of this test binary started with the marker in its
/// environment. The child must fail and report the destructor's own message.
#[test]
fn scenarios_frontend_propagates_a_panicking_override_destructor() {
    let exe = std::env::current_exe().expect("the test binary path must be available");
    let output = std::process::Command::new(exe)
        .args([
            "--test-threads=1",
            "--nocapture",
            "cleanup_panic_child_scenarios::",
        ])
        .env(CHILD_MARKER, "1")
        .output()
        .expect("the child test binary must start");
    assert!(
        !output.status.success(),
        "the generated scenarios! test must fail when its override destructor panics; status: {}, stdout: {}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        combined.contains(PANIC_MESSAGE),
        "the child failure must report the destructor panic message; got: {combined}",
    );
}
