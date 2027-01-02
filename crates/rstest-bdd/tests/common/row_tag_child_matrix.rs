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
//!
//! A forced-failure case fails either because the row policy forced it to or
//! because a harness assertion panicked after the panic was caught. Both look
//! like `FAILED`, so the harness prints [`ASSERTION_MARKER`] with the scenario
//! name only after every assertion has passed, immediately before it resumes
//! the expected panic. The parent requires that marker for each expected
//! failure, which is what distinguishes a verified case from a broken harness.

use std::{process::Command, time::Duration};

use rstest_bdd_harness::nested_cargo::{ProcessCapture, run_bounded_capture};

/// Environment marker set only in a matrix child process.
pub(crate) const CHILD_MARKER: &str = "RSTEST_BDD_ROW_TAG_MATRIX";

/// Prefix of the line a harness prints after all its case assertions pass.
///
/// The line names the scenario, so a child that runs several cases still ties
/// each success marker to the case whose forced failure was expected.
pub(crate) const ASSERTION_MARKER: &str = "__RSTEST_BDD_ROW_TAG_ASSERTIONS_PASSED__";

/// Whether this process is a matrix child.
pub(crate) fn is_child_env() -> bool { std::env::var_os(CHILD_MARKER).is_some() }

/// Wall-clock bound for one child test process.
const CHILD_TIMEOUT: Duration = Duration::from_secs(120);

/// Per-stream cap on retained child output, leaving room for both streams.
const STREAM_LIMIT: usize = 32 * 1024;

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
    /// Scenario names whose assertion-success markers the child must print.
    ///
    /// One entry per expected forced failure; the harness prints the marker
    /// only after its report, policy, provider, and bypass assertions pass.
    pub(crate) expected_assertions: &'static [&'static str],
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
    let capture = run_child(case.filter, case.fail_on_skipped);
    assert_complete_child_capture(case.filter, &capture);
    check_child_outcome(case, capture.child().succeeded(), &child_output(&capture));
}

/// Assert one child's status, selected cases, markers, and output.
///
/// Split from the process run so the marker contract can be tested against a
/// synthetic transcript, including the negative case where an expected failure
/// carries no marker because an assertion panicked before it was printed.
fn check_child_outcome(case: &ChildCase, succeeded: bool, text: &str) {
    assert!(
        !text.contains("running 0 tests"),
        "case {:?}: filter {:?} selected no tests:\n{text}",
        case.label,
        case.filter,
    );
    assert!(
        text.contains("test result:"),
        "case {:?}: the child transcript is incomplete (no libtest summary):\n{text}",
        case.label,
    );
    assert_eq!(
        !succeeded, case.should_fail,
        "case {:?}: child run for {:?} (fail_on_skipped={}) had the wrong status:\n{text}",
        case.label, case.filter, case.fail_on_skipped,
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
    let markers: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix(ASSERTION_MARKER))
        .map(|rest| rest.trim_start_matches([':', ' ']))
        .collect();
    assert_eq!(
        markers.len(),
        case.expected_assertions.len(),
        "case {:?}: the child must print one assertion marker per expected failure:\n{text}",
        case.label,
    );
    for expected in case.expected_assertions {
        assert!(
            markers.iter().any(|marker| marker == expected),
            "case {:?}: assertion marker for {expected:?} is missing:\n{text}",
            case.label,
        );
    }
}

/// Run the generated tests in a bounded child test process under a skip policy.
fn run_child(filter: &str, fail_on_skipped: bool) -> ProcessCapture {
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
    match run_bounded_capture(&mut command, CHILD_TIMEOUT, STREAM_LIMIT) {
        Ok(capture) => capture,
        Err(error) => panic!("child test process for {filter:?} should run: {error}"),
    }
}

/// Require both child streams to have reached EOF without discarded excess.
fn assert_complete_child_capture(filter: &str, capture: &ProcessCapture) {
    for (name, stream) in [("stdout", capture.stdout()), ("stderr", capture.stderr())] {
        assert!(
            stream.complete_bytes().is_some(),
            "child {name} for {filter:?} was incomplete ({}); bytes:\n{}",
            stream.terminal_description(),
            String::from_utf8_lossy(stream.bytes()),
        );
    }
}

/// Combine a child's standard streams for assertion diagnostics.
fn child_output(capture: &ProcessCapture) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(capture.stdout().bytes()),
        String::from_utf8_lossy(capture.stderr().bytes()),
    )
}

/// A forced-failure transcript without its marker must be rejected.
///
/// This is the negative control for the marker contract: the status, result
/// line, and forced-failure text all look correct, so only the missing marker
/// distinguishes a harness assertion panic from the intended failure.
#[test]
fn a_forced_failure_without_its_assertion_marker_is_rejected() {
    let case = ChildCase {
        label: "negative control",
        filter: "unused",
        fail_on_skipped: true,
        expected_results: &["test negative::case_1 ... FAILED"],
        expected_assertions: &["Check <provider>"],
        should_fail: true,
    };
    let text = concat!(
        "test negative::case_1 ... FAILED\n",
        "Scenario skipped with fail_on_skipped enabled\n",
        "test result: FAILED. 0 passed; 1 failed\n",
    );
    let outcome = std::panic::catch_unwind(|| check_child_outcome(&case, false, text));
    assert!(
        outcome.is_err(),
        "a forced failure without its assertion marker must be rejected",
    );
}

/// A transcript carrying the marker for every expected failure is accepted.
#[test]
fn an_assertion_marker_for_every_expected_failure_is_accepted() {
    let case = ChildCase {
        label: "positive control",
        filter: "unused",
        fail_on_skipped: true,
        expected_results: &["test positive::case_1 ... FAILED"],
        expected_assertions: &["Check <provider>"],
        should_fail: true,
    };
    let text = format!(
        concat!(
            "test positive::case_1 ... FAILED\n",
            "Scenario skipped with fail_on_skipped enabled\n",
            "{}: Check <provider>\n",
            "test result: FAILED. 0 passed; 1 failed\n",
        ),
        ASSERTION_MARKER,
    );
    check_child_outcome(&case, false, &text);
}
