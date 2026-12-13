//! Behavioural tests for readable Scenario Outline case names.
//!
//! The generated tests are the system under test. This module binds both
//! macros to outlines whose labels exercise block prefixes, empty rows, tag
//! filtering, keyword and digit sanitization, and collisions. Its `#[test]`
//! helpers re-run the test binary with `--list` and `--exact`, so the names and
//! the name-to-row association are observed at the libtest boundary rather than
//! inferred from token strings.

use std::{
    cell::RefCell,
    ffi::OsStr,
    path::PathBuf,
    process::{Command, Output},
};

use rstest_bdd_macros::{given, scenario, scenarios};

/// Marks only the child process that must observe a row failure.
const FAILURE_MARKER: &str = "RSTEST_BDD_OUTLINE_FAILURE_LABEL";

thread_local! {
    /// Label substituted into the step that ran on this test thread.
    static RECORDED_LABEL: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Records the substituted label so the scenario body can compare it with the
/// case parameters rstest supplied for the same row.
#[given("the label {label:string} is recorded")]
fn record_label(label: String) { RECORDED_LABEL.with(|slot| *slot.borrow_mut() = Some(label)); }

/// Fails only when the parent deliberately injects this row's label into the
/// child process, keeping the normal suite green.
#[given("the label {label:string} is checked")]
fn check_label(label: String) {
    if std::env::var_os(FAILURE_MARKER).as_deref() == Some(OsStr::new(label.as_str())) {
        panic!("intentional failure for row `{label}`");
    }
}

/// Shared step used by the Examples-backed scenario without placeholders.
#[given("a precondition")]
fn precondition() {}

/// Unfiltered placeholder outline: covers the empty row and the two colliding
/// `Repeated` labels.
#[scenario(path = "tests/features/outline_case_names/placeholder.feature")]
fn placeholder_all(label: String) { assert_recorded_label(&label); }

/// Filtered placeholder outline: the first `Repeated` row is pruned, so the
/// survivor must keep its `_2` suffix while rstest renumbers the prefix.
#[scenario(
    path = "tests/features/outline_case_names/placeholder.feature",
    tags = "@fast"
)]
fn placeholder_fast(label: String) { assert_recorded_label(&label); }

/// Examples-backed scenario whose steps contain no placeholders.
#[scenario(path = "tests/features/outline_case_names/regular.feature")]
fn regular_rows(label: String) { let _ = label; }

/// Failure fixture for the `#[scenario]` macro; the normal suite passes because
/// the failure marker is absent.
#[scenario(path = "tests/features/outline_case_names_failure/failure.feature")]
fn failure_rows(label: String) { let _ = label; }

scenarios!("tests/features/outline_case_names");
scenarios!("tests/features/outline_case_names_failure");

/// Compare the label recorded by the executed step with the case parameter.
fn assert_recorded_label(expected: &str) {
    let recorded = RECORDED_LABEL.with(|slot| slot.borrow_mut().take());
    assert_eq!(
        recorded.as_deref(),
        Some(expected),
        "the substituted step must run with the same row as its case parameters",
    );
}

/// Path to this integration-test binary.
fn test_binary() -> PathBuf {
    let Ok(path) = std::env::current_exe() else {
        panic!("the test binary path should be available");
    };
    path
}

/// Run this test binary with the supplied libtest arguments.
fn run_libtest(arguments: &[&str], failure_label: Option<&str>) -> Output {
    let mut command = Command::new(test_binary());
    command.args(arguments);
    if let Some(label) = failure_label {
        command.env(FAILURE_MARKER, label);
    }
    let Ok(output) = command.output() else {
        panic!("the test binary should start and finish");
    };
    output
}

/// The test names libtest reports for this binary.
fn listed_tests() -> Vec<String> {
    let output = run_libtest(&["--list"], None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "`--list` should succeed; stderr: {stderr}",
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .map(str::to_owned)
        .collect()
}

/// Assert that libtest lists `expected`.
fn assert_listed(names: &[String], expected: &str) {
    assert!(
        names.iter().any(|name| name == expected),
        "libtest should list `{expected}`; listed names: {names:?}",
    );
}

/// Assert that libtest lists no test named `unexpected`.
fn assert_not_listed(names: &[String], unexpected: &str) {
    assert!(
        !names.iter().any(|name| name == unexpected),
        "libtest should not list `{unexpected}`; listed names: {names:?}",
    );
}

/// Assert the child ran exactly `name` and reached the expected verdict.
fn assert_libtest_verdict(output: &Output, name: &str, passed: bool) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let verdict = if passed { "ok" } else { "FAILED" };
    assert!(
        stdout.contains(&format!("test {name} ... {verdict}")),
        "libtest should report `test {name} ... {verdict}`; stdout: {stdout}\nstderr: {stderr}",
    );
    let summary = if passed { "1 passed;" } else { "1 failed;" };
    assert!(
        stdout.contains(summary),
        "libtest should report `{summary}`; stdout: {stdout}\nstderr: {stderr}",
    );
    assert_eq!(
        output.status.success(),
        passed,
        "the child exit status should agree with the libtest verdict; \
         stdout: {stdout}\nstderr: {stderr}",
    );
}

#[test]
fn libtest_lists_readable_names_for_both_macros() {
    let names = listed_tests();

    for expected in [
        "placeholder_all::case_1_alpha_basic",
        "placeholder_all::case_2_alpha_pro",
        "placeholder_all::case_3_repeated_same",
        "placeholder_all::case_4_repeated_same_2",
        "placeholder_fast::case_1_repeated_same_2",
        "regular_rows::case_1_type_",
        "regular_rows::case_2_v_5",
        "outline_case_names_scenarios::placeholder_running_rows::case_1_alpha_basic",
        "outline_case_names_scenarios::placeholder_running_rows::case_2_alpha_pro",
        "outline_case_names_scenarios::placeholder_running_rows::case_3_repeated_same",
        "outline_case_names_scenarios::placeholder_running_rows::case_4_repeated_same_2",
        "outline_case_names_scenarios::regular_rows_without_placeholders::case_1_type_",
        "outline_case_names_scenarios::regular_rows_without_placeholders::case_2_v_5",
    ] {
        assert_listed(&names, expected);
    }

    assert_not_listed(&names, "placeholder_fast::case_1_repeated_same");
    assert_not_listed(&names, "placeholder_all::case_2");
}

#[test]
fn the_case_after_an_empty_row_runs_its_own_substituted_steps() {
    let name = "placeholder_all::case_2_alpha_pro";
    let output = run_libtest(&["--exact", name, "--nocapture"], None);
    assert_libtest_verdict(&output, name, true);
}

#[test]
fn a_filtered_row_keeps_its_collision_suffix() {
    let name = "placeholder_fast::case_1_repeated_same_2";
    let output = run_libtest(&["--exact", name, "--nocapture"], None);
    assert_libtest_verdict(&output, name, true);
}

#[test]
fn the_regular_path_names_keywords_and_digits() {
    for name in ["regular_rows::case_1_type_", "regular_rows::case_2_v_5"] {
        let output = run_libtest(&["--exact", name, "--nocapture"], None);
        assert_libtest_verdict(&output, name, true);
    }
}

#[test]
fn scenarios_macro_runs_the_case_after_an_empty_row() {
    let name = "outline_case_names_scenarios::placeholder_running_rows::case_2_alpha_pro";
    let output = run_libtest(&["--exact", name, "--nocapture"], None);
    assert_libtest_verdict(&output, name, true);
}

#[test]
fn a_failing_scenario_case_reports_its_row_name() {
    let failing = "failure_rows::case_2_broken";
    let output = run_libtest(&["--exact", failing, "--nocapture"], Some("broken"));
    assert_libtest_verdict(&output, failing, false);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        format!("{stdout}{stderr}").contains("intentional failure for row `broken`"),
        "the failing row's message should reach the child output; \
         stdout: {stdout}\nstderr: {stderr}",
    );

    let sibling = "failure_rows::case_1_fine";
    let output = run_libtest(&["--exact", sibling, "--nocapture"], Some("broken"));
    assert_libtest_verdict(&output, sibling, true);
}

#[test]
fn a_failing_scenarios_case_reports_its_row_name() {
    let failing = "outline_case_names_failure_scenarios::failure_a_row_checks::case_2_broken";
    let output = run_libtest(&["--exact", failing, "--nocapture"], Some("broken"));
    assert_libtest_verdict(&output, failing, false);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        format!("{stdout}{stderr}").contains("intentional failure for row `broken`"),
        "the failing row's message should reach the child output; \
         stdout: {stdout}\nstderr: {stderr}",
    );

    let sibling = "outline_case_names_failure_scenarios::failure_a_row_checks::case_1_fine";
    let output = run_libtest(&["--exact", sibling, "--nocapture"], Some("broken"));
    assert_libtest_verdict(&output, sibling, true);
}
