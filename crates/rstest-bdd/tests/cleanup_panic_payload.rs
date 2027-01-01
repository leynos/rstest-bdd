//! A panic payload whose own destructor panics is disposed safely.
//!
//! `std::panic::panic_any` lets a destructor raise a payload carrying a type
//! with its own panicking `Drop`. A bare drop of such a payload during cleanup,
//! or while another panic unwinds, either escapes cleanup or aborts the process
//! before the original failure is reported. These tests drive that edge through
//! both a generated-test scope and the public runner, and check through child
//! copies of this test binary that no case aborts.

use std::panic::{AssertUnwindSafe, catch_unwind};

use rstest::fixture;
use rstest_bdd::{
    InsertOutcome,
    StepContext,
    runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario},
};
use rstest_bdd_harness::nested_cargo::run_bounded;
use rstest_bdd_macros::{given, scenario, then, when};

/// The marker that runs a child test case for payload disposal.
const PAYLOAD_CHILD_MARKER: &str = "RSTEST_BDD_CLEANUP_PAYLOAD_CHILD";

/// The prefix a plain payload destructor panics with.
const PLAIN_PANIC_MESSAGE: &str = "plain payload destructor panic marker";

/// A panic payload whose own destructor panics.
///
/// The two flags distinguish the two override types in the child's output, so
/// the test can observe that both destructors ran, not only the resumed one.
struct HostilePayload {
    /// Whether this payload belongs to the second override.
    second: bool,
}

impl Drop for HostilePayload {
    fn drop(&mut self) {
        assert!(!self.second, "second hostile payload destructor");
        panic!("first hostile payload destructor");
    }
}

/// A value whose destructor warns and then raises [`HostilePayload`] when armed.
struct HostileDrop {
    /// Whether this value's destructor panics.
    panics: bool,
}

impl Drop for HostileDrop {
    fn drop(&mut self) {
        if !self.panics {
            return;
        }
        std::panic::panic_any(HostilePayload { second: false });
    }
}

/// A value whose destructor raises a plain string panic when armed.
struct PlainDrop {
    /// Whether this value's destructor panics.
    panics: bool,
}

impl Drop for PlainDrop {
    fn drop(&mut self) {
        assert!(!self.panics, "{PLAIN_PANIC_MESSAGE}");
    }
}

/// A second distinct hostile-drop type for the two-override scenario.
struct SecondHostileDrop {
    /// Whether this value's destructor panics.
    panics: bool,
}

impl Drop for SecondHostileDrop {
    fn drop(&mut self) {
        if !self.panics {
            return;
        }
        std::panic::panic_any(HostilePayload { second: true });
    }
}

/// The fixture type that makes the first hostile drop a recorded override.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn hostile_drop() -> HostileDrop { HostileDrop { panics: false } }

/// The fixture type for the second hostile drop.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn second_hostile_drop() -> SecondHostileDrop { SecondHostileDrop { panics: false } }

/// Clear the hostile payload log at the start of each scenario.
#[given("the hostile payload log is empty")]
fn the_hostile_payload_log_is_empty() {}

/// Return a hostile-drop override in the armed child process.
#[when("a step returns a hostile payload")]
fn a_step_returns_a_hostile_payload(hostile_drop: &HostileDrop) -> HostileDrop {
    let _ = hostile_drop;
    HostileDrop {
        panics: std::env::var_os(PAYLOAD_CHILD_MARKER).is_some(),
    }
}

/// Return a second hostile-drop override in the armed child process.
#[when("a step returns a second hostile payload")]
fn a_step_returns_a_second_hostile_payload(
    second_hostile_drop: &SecondHostileDrop,
) -> SecondHostileDrop {
    let _ = second_hostile_drop;
    SecondHostileDrop {
        panics: std::env::var_os(PAYLOAD_CHILD_MARKER).is_some(),
    }
}

/// The hostile payload scenario body runs after the override is recorded.
#[then("the hostile payload body runs")]
fn the_hostile_payload_body_runs() {}

/// Fail the hostile payload scenario while a hostile override is retained.
#[when("the hostile payload step fails")]
fn the_hostile_payload_step_fails() -> Result<(), &'static str> {
    Err("the hostile payload step failed")
}

/// A generated `#[scenario]` whose two hostile payloads both drop.
#[scenario(
    path = "tests/features/cleanup_panic_payload.feature",
    name = "two hostile payloads are disposed without aborting the generated test"
)]
#[ignore = "exercised by the hostile payload child test"]
fn hostile_payload_two_override_scenario(
    hostile_drop: HostileDrop,
    second_hostile_drop: SecondHostileDrop,
) {
    let _ = (hostile_drop, second_hostile_drop);
}

/// A failing `#[scenario]` whose hostile payload unwinds during cleanup.
#[scenario(
    path = "tests/features/cleanup_panic_payload.feature",
    name = "a failing scenario with a hostile payload keeps the step failure"
)]
#[ignore = "exercised by the hostile payload child test"]
fn hostile_payload_failing_scenario(hostile_drop: HostileDrop) { let _ = hostile_drop; }

/// The public runner disposes a hostile payload without unwinding.
///
/// The runner's `ScenarioScope::new` drops the hostile override whose payload
/// destructor panics. Its contract is that cleanup never unwinds out of
/// `run_scenario`, so the result must be `Ok` and no panic may escape.
#[test]
fn public_runner_disposes_a_hostile_payload_without_unwinding() {
    let mut ctx = StepContext::default();
    let fixture = HostileDrop { panics: false };
    ctx.insert("hostile_drop", &fixture);
    let inserted = ctx.insert_value(Box::new(HostileDrop { panics: true }));
    assert!(
        matches!(inserted, InsertOutcome::Inserted(None)),
        "the hostile payload override must be recorded",
    );
    let plan = ScenarioPlanBuilder::new("Hostile", "notes/cleanup_panic_payload.md").build();
    let scope = ScenarioScope::new(&mut ctx);
    let outcome = catch_unwind(AssertUnwindSafe(|| run_scenario(&plan, scope)));
    let Ok(outcome) = outcome else {
        panic!("run_scenario must return an outcome rather than unwinding from cleanup");
    };
    assert!(
        outcome.steps().is_empty(),
        "the empty plan must produce an outcome with no step records",
    );
}

/// The generated-test scope disposes both hostile payloads without aborting.
#[test]
fn generated_scope_disposes_two_hostile_payloads_without_aborting() {
    let (status, combined) = run_child("hostile_payload_two_override_scenario");
    assert!(
        !child_aborted(&combined),
        "the child must not abort while disposing hostile payloads; got: {combined}",
    );
    assert_normal_test_failure(status, &combined);
    assert!(
        combined.contains("first hostile payload destructor")
            && combined.contains("second hostile payload destructor"),
        "the child must drop both hostile overrides before resuming the first panic; got: {combined}",
    );
}

/// A failing scenario keeps its step failure while a hostile payload unwinds.
#[test]
fn failing_scenario_keeps_its_step_failure_with_a_hostile_payload() {
    let (status, combined) = run_child("hostile_payload_failing_scenario");
    assert!(
        !child_aborted(&combined),
        "the child must not abort while a hostile payload unwinds with the step failure; got: {combined}",
    );
    assert_normal_test_failure(status, &combined);
    assert!(
        combined.contains("the hostile payload step failed"),
        "the child must report the step failure rather than the payload destructor; got: {combined}",
    );
}

/// The generated-test scope resumes a plain cleanup payload after draining.
///
/// This is the ordinary two-act path: `clear_values` returns the first payload
/// and the generated-test scope resumes it, so the test observes the
/// destructor's own message. A plain payload's own destructor does not panic,
/// so the guarded dispose path is not engaged here; that path is covered by
/// the hostile payload cases.
#[test]
fn generated_scope_resumes_the_first_plain_payload() {
    let mut ctx = StepContext::default();
    let fixture = PlainDrop { panics: false };
    ctx.insert("plain_drop", &fixture);
    let inserted = ctx.insert_value(Box::new(PlainDrop { panics: true }));
    assert!(
        matches!(inserted, InsertOutcome::Inserted(None)),
        "the plain override must be recorded",
    );
    let escaped = catch_unwind(AssertUnwindSafe(|| {
        let scope = rstest_bdd::__macro_support::generated_scenario_scope(&mut ctx);
        drop(scope);
    }));
    let Err(payload) = escaped else {
        panic!("a plain panicking override must be resumed by the scope");
    };
    assert!(
        rstest_bdd::panic_message(payload.as_ref()).contains(PLAIN_PANIC_MESSAGE),
        "the resumed panic must carry the destructor's message; got: {}",
        rstest_bdd::panic_message(payload.as_ref()),
    );
}

/// Whether child output shows a process abort from a double panic.
fn child_aborted(combined: &str) -> bool {
    combined.contains("aborting")
        || combined.contains("panic in a destructor during cleanup")
        || combined.contains("core dumped")
}

/// Assert the child exited as a normal failing test, not as success or a signal.
///
/// The output text alone cannot tell a failing test from a process killed by a
/// signal: a signal-terminated child prints nothing about its exit. The test
/// harness normally exits with status 101 when a test fails; a child that exits
/// 0 would mean the panic was swallowed, and one terminated by a signal means
/// the process aborted or was killed. Only a non-zero normal exit is accepted.
fn assert_normal_test_failure(status: std::process::ExitStatus, combined: &str) {
    assert!(
        !status.success(),
        "the child test must fail rather than exit successfully; status: {status}, got: {combined}",
    );
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert!(
            status.signal().is_none(),
            "the child must exit normally with a failure status, not by signal; status: {status}, got: {combined}",
        );
    }
}

/// Run one ignored generated test in a child test binary.
///
/// Returns the child's exit status and its combined standard output and error.
fn run_child(test_name: &str) -> (std::process::ExitStatus, String) {
    let Ok(executable) = std::env::current_exe() else {
        panic!("the test binary path must be available");
    };
    let mut command = std::process::Command::new(executable);
    command
        .args(["--exact", test_name, "--ignored", "--test-threads=1"])
        .env(PAYLOAD_CHILD_MARKER, "1")
        .env_remove("RUST_BACKTRACE");
    let Ok(output) = run_bounded(&mut command) else {
        panic!("the hostile payload child must finish");
    };
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    (output.status, combined)
}
