//! Shared child-process matrix for per-row Examples tag policy tests.
//!
//! Both macro entry points run their generated `rstest` cases in a child test
//! process so the test outcomes, not only the token helpers, prove that each
//! case binds the intended Examples row. This module owns the bounded child
//! execution and the assertions; each test binary supplies the libtest filters
//! for its own generated tests.

use std::{
    process::{Command, Output},
    time::Duration,
};

use rstest_bdd_harness::nested_cargo::run_bounded_with_timeout;

/// Wall-clock bound for one child test process.
const CHILD_TIMEOUT: Duration = Duration::from_secs(120);

/// Cap on captured child output retained for assertions and diagnostics.
const MAX_CHILD_OUTPUT: usize = 64 * 1024;

/// One generated-case invocation in a policy matrix.
pub(crate) struct ChildCase {
    /// Label used in assertion diagnostics.
    pub(crate) label: &'static str,
    /// Libtest filter selecting the generated test.
    pub(crate) filter: &'static str,
    /// Whether the child runs with fail-on-skipped enabled.
    pub(crate) fail_on_skipped: bool,
    /// Result substrings the child must print, in case order.
    pub(crate) expected_results: &'static [&'static str],
    /// Whether the child must exit non-zero.
    pub(crate) should_fail: bool,
}

/// Run every matrix case in order, stopping at the first failure.
pub(crate) fn run_matrix(cases: &[ChildCase]) {
    for case in cases {
        assert_child_case(case);
    }
}

/// Run one child invocation and assert its status, selected cases, and output.
fn assert_child_case(case: &ChildCase) {
    let output = run_child(case.filter, case.fail_on_skipped);
    let text = child_output(&output);
    assert!(
        !text.contains("running 0 tests"),
        "case {:?}: filter {:?} selected no tests:\n{text}",
        case.label,
        case.filter,
    );
    assert_eq!(
        !output.status.success(),
        case.should_fail,
        "case {:?}: child run for {:?} (fail_on_skipped={}) had the wrong status:\n{text}",
        case.label,
        case.filter,
        case.fail_on_skipped,
    );
    for expected in case.expected_results {
        assert!(
            text.contains(expected),
            "case {:?}: child output should contain {expected:?}:\n{text}",
            case.label,
        );
    }
    if case.fail_on_skipped && case.should_fail {
        assert!(
            text.contains("Scenario skipped with fail_on_skipped enabled"),
            "case {:?}: the forced failure should report the row policy:\n{text}",
            case.label,
        );
    }
}

/// Run the generated tests in a bounded child test process under a skip policy.
fn run_child(filter: &str, fail_on_skipped: bool) -> Output {
    let Ok(exe) = std::env::current_exe() else {
        panic!("test binary path should resolve");
    };
    let mut command = Command::new(exe);
    command
        .args(["--test-threads=1", "--nocapture", filter])
        .env(
            "RSTEST_BDD_FAIL_ON_SKIPPED",
            if fail_on_skipped { "1" } else { "0" },
        );
    let output = match run_bounded_with_timeout(&mut command, CHILD_TIMEOUT) {
        Ok(output) => output,
        Err(error) => panic!("child test process for {filter:?} should run: {error}"),
    };
    assert!(
        output.stdout.len() + output.stderr.len() <= MAX_CHILD_OUTPUT,
        "child output for {filter:?} exceeded {MAX_CHILD_OUTPUT} bytes",
    );
    output
}

/// Combine a child's standard streams for assertion diagnostics.
fn child_output(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    )
}
