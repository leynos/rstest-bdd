//! Shared child-process matrix for per-row Examples tag policy tests.
//!
//! Both macro entry points run their generated `rstest` cases in a child test
//! process so the test outcomes, not only the token helpers, prove that each
//! case binds the intended Examples row. This module owns the bounded child
//! execution and the assertions; each test binary supplies the libtest filters
//! and full case names for its own generated tests.
//!
//! The marker is set only in a matrix child. The generated tests that run
//! during ordinary discovery see it unset and keep their skipping steps inert,
//! so a process-wide `RSTEST_BDD_FAIL_ON_SKIPPED=1` cannot turn the parent
//! suite red; the matrix alone applies the policy.

use std::{
    process::{Command, Output},
    time::Duration,
};

use rstest_bdd_harness::nested_cargo::run_bounded_with_timeout_and_output_limit;

/// Environment marker set only in a matrix child process.
pub(crate) const CHILD_MARKER: &str = "RSTEST_BDD_ROW_TAG_MATRIX";

/// Whether this process is a matrix child.
pub(crate) fn is_child_env() -> bool { std::env::var_os(CHILD_MARKER).is_some() }

/// Wall-clock bound for one child test process.
const CHILD_TIMEOUT: Duration = Duration::from_secs(120);

/// Cap on total captured child output retained for assertions.
const MAX_CHILD_OUTPUT: usize = 64 * 1024;

/// Per-stream cap; the two streams together stay within [`MAX_CHILD_OUTPUT`].
const STREAM_LIMIT: usize = MAX_CHILD_OUTPUT / 2;

/// One generated-case invocation in a policy matrix.
pub(crate) struct ChildCase {
    /// Label used in assertion diagnostics.
    pub(crate) label: &'static str,
    /// Libtest filter selecting the generated test's cases.
    pub(crate) filter: &'static str,
    /// Whether the child runs with fail-on-skipped enabled.
    pub(crate) fail_on_skipped: bool,
    /// Full result lines the child must print, in case order.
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
    let result_lines = text
        .lines()
        .filter(|line| line.starts_with("test ") && line.contains(" ... "))
        .count();
    assert_eq!(
        result_lines,
        case.expected_results.len(),
        "case {:?}: filter {:?} selected the wrong number of cases:\n{text}",
        case.label,
        case.filter,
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
        )
        .env(CHILD_MARKER, "1");
    let output = match run_bounded_with_timeout_and_output_limit(
        &mut command,
        CHILD_TIMEOUT,
        STREAM_LIMIT,
    ) {
        Ok(output) => output,
        Err(error) => panic!("child test process for {filter:?} should run: {error}"),
    };
    assert!(
        output.stdout.len() <= STREAM_LIMIT && output.stderr.len() <= STREAM_LIMIT,
        "child output for {filter:?} exceeded the {STREAM_LIMIT}-byte per-stream limit",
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
