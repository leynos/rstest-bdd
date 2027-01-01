//! Behavioural tests for readable Scenario Outline case names.
//!
//! The generated tests are the system under test. This module binds both
//! macros to outlines whose labels exercise block prefixes, empty rows, tag
//! filtering, keyword and digit sanitization, and collisions. Its `#[test]`
//! helpers re-run the test binary with `--list` and `--exact`, so the names and
//! the name-to-row association are observed at the libtest boundary rather than
//! inferred from token strings.
//!
//! `#![deny(warnings)]` makes this binary a real lint oracle for the generated
//! `case::<label>` identifiers: this target compiles the `#[cfg(test)]` case
//! modules rstest emits, so a `non_snake_case` case name fails the build here
//! (the `outline_case_names_lint_clean` trybuild fixture builds a `--bin` and
//! so does not see cfg(test) code).

#![deny(warnings)]

use std::{
    cell::RefCell,
    ffi::OsStr,
    fmt::Display,
    path::PathBuf,
    process::{Command, Output},
    time::Duration,
};

use rstest_bdd_harness::nested_cargo;
use rstest_bdd_macros::{given, scenario, scenarios};

/// Marks only the child process that must observe a row failure.
const FAILURE_MARKER: &str = "RSTEST_BDD_OUTLINE_FAILURE_LABEL";

thread_local! {
    /// Label substituted into the step that ran on this test thread.
    static RECORDED_LABEL: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// A generated Rust test path, such as `placeholder_all::case_1_alpha_basic`.
///
/// Carrying the name as a domain value keeps the helpers' signatures free of
/// bare strings and makes "select this exact case" self-documenting.
#[derive(Clone, Copy)]
struct TestName(&'static str);

impl TestName {
    /// The libtest path this name selects.
    fn as_libtest_filter(self) -> &'static str { self.0 }
}

impl Display for TestName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

/// The expected outcome of running one generated case in a child process.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// libtest reported `ok` and a one-passed summary.
    Passed,
    /// libtest reported `FAILED` and a one-failed summary.
    Failed,
}

/// The arguments the child test binary runs under.
#[derive(Clone, Copy)]
struct ChildRun {
    /// The case the child executes.
    case: TestName,
    /// The expected libtest verdict.
    verdict: Verdict,
    /// The row label to inject as the forced-failure marker, if any.
    failure_label: Option<&'static str>,
}

impl ChildRun {
    /// Run one passing case without forcing any failure.
    const fn passing(case: TestName) -> Self {
        Self {
            case,
            verdict: Verdict::Passed,
            failure_label: None,
        }
    }

    /// Run one case with the failure marker set to `failure_label`.
    const fn with_marker(case: TestName, verdict: Verdict, failure_label: &'static str) -> Self {
        Self {
            case,
            verdict,
            failure_label: Some(failure_label),
        }
    }
}

/// Records the substituted label so the scenario body can compare it with the
/// case parameters rstest supplied for the same row.
#[given("the label {label} is recorded")]
fn record_label(label: String) { RECORDED_LABEL.with(|slot| *slot.borrow_mut() = Some(label)); }

/// Fails only when the parent deliberately injects this row's label into the
/// child process, keeping the normal suite green.
#[given("the label {label} is checked")]
fn check_label(label: String) {
    assert!(
        std::env::var_os(FAILURE_MARKER).as_deref() != Some(OsStr::new(label.as_str())),
        "intentional failure for row `{label}`",
    );
}

/// Shared step used by the Examples-backed scenario without placeholders.
#[given("a precondition")]
fn precondition() {}

/// Unfiltered placeholder outline: covers the empty row and the two colliding
/// `Repeated` labels.
#[scenario(path = "tests/features/outline_case_names/placeholder.feature")]
fn placeholder_all(label: &'static str) { assert_recorded_label(label); }

/// Filtered placeholder outline: the first `Repeated` row is pruned, so the
/// survivor must keep its `_2` suffix while rstest renumbers the prefix.
#[scenario(
    path = "tests/features/outline_case_names/placeholder.feature",
    tags = "@fast"
)]
fn placeholder_fast(label: &'static str) { assert_recorded_label(label); }

/// Examples-backed scenario whose steps contain no placeholders.
#[scenario(path = "tests/features/outline_case_names/regular.feature")]
fn regular_rows(label: &'static str) { let _ = label; }

/// Failure fixture for the `#[scenario]` macro; the normal suite passes because
/// the failure marker is absent.
#[scenario(path = "tests/features/outline_case_names_failure/failure.feature")]
fn failure_rows(label: &'static str) { let _ = label; }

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

/// Wall-clock bound for one child libtest run.
///
/// The child is this already-built binary re-run over a single case, so it
/// finishes in well under a second; the bound exists to turn a hung generated
/// case into a named timeout instead of a CI job-limit kill.
const CHILD_RUN_TIMEOUT: Duration = Duration::from_secs(60);

/// Run this test binary with the supplied libtest arguments.
fn run_libtest(arguments: &[&str], failure_label: Option<&'static str>) -> Output {
    let mut command = Command::new(test_binary());
    command.args(arguments);
    if let Some(label) = failure_label {
        command.env(FAILURE_MARKER, label);
    }
    let Ok(output) = nested_cargo::run_bounded_with_timeout(&mut command, CHILD_RUN_TIMEOUT) else {
        panic!("the test binary should start and finish within {CHILD_RUN_TIMEOUT:?}");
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

/// Whether libtest lists `case`.
fn is_listed(names: &[String], case: TestName) -> bool { names.iter().any(|name| name == case.0) }

/// The combined stdout and stderr of a finished child.
fn child_output(output: &Output) -> String {
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    combined
}

/// Run one case through `ChildRun` and assert its libtest verdict.
fn assert_child_run(run: ChildRun) {
    let name = run.case.as_libtest_filter();
    let output = run_libtest(&["--exact", name, "--nocapture"], run.failure_label);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let marker = match run.verdict {
        Verdict::Passed => "ok",
        Verdict::Failed => "FAILED",
    };
    assert!(
        stdout.contains(&format!("test {name} ... {marker}")),
        "libtest should report `test {name} ... {marker}`; stdout: {stdout}",
    );
    let summary = match run.verdict {
        Verdict::Passed => "1 passed;",
        Verdict::Failed => "1 failed;",
    };
    assert!(
        stdout.contains(summary),
        "libtest should report `{summary}`; stdout: {stdout}",
    );
    assert_eq!(
        output.status.success(),
        run.verdict == Verdict::Passed,
        "the child exit status should agree with the libtest verdict; stdout: {stdout}",
    );
}

#[test]
fn libtest_lists_readable_names_for_both_macros() {
    let names = listed_tests();

    for case in [
        TestName("placeholder_all::case_1_alpha_basic"),
        TestName("placeholder_all::case_2_alpha_pro"),
        TestName("placeholder_all::case_3_repeated_same"),
        TestName("placeholder_all::case_4_repeated_same_2"),
        TestName("placeholder_fast::case_1_repeated_same_2"),
        TestName("regular_rows::case_1_type_"),
        TestName("regular_rows::case_2_v_5"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_1_alpha_basic"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_2_alpha_pro"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_3_repeated_same"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_4_repeated_same_2"),
        TestName("outline_case_names_scenarios::regular_rows_without_placeholders::case_1_type_"),
        TestName("outline_case_names_scenarios::regular_rows_without_placeholders::case_2_v_5"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay_1"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay_2"),
        TestName("outline_case_names_scenarios::billing_late_pay"),
        TestName("outline_case_names_scenarios::billing_late_pay_1"),
        TestName("outline_case_names_scenarios::occupied_rows::case_1_same_2"),
        TestName("outline_case_names_scenarios::occupied_rows::case_2_same"),
        TestName("outline_case_names_scenarios::occupied_rows::case_3_same_3"),
    ] {
        assert!(
            is_listed(&names, case),
            "libtest should list `{case}`; listed names: {names:?}",
        );
    }

    for absent in [
        TestName("placeholder_fast::case_1_repeated_same"),
        TestName("placeholder_all::case_2"),
    ] {
        assert!(
            !is_listed(&names, absent),
            "libtest should not list `{absent}`; listed names: {names:?}",
        );
    }
}

#[test]
fn the_case_after_an_empty_row_runs_its_own_substituted_steps() {
    assert_child_run(ChildRun::passing(TestName(
        "placeholder_all::case_2_alpha_pro",
    )));
}

#[test]
fn a_filtered_row_keeps_its_collision_suffix() {
    assert_child_run(ChildRun::passing(TestName(
        "placeholder_fast::case_1_repeated_same_2",
    )));
}

#[test]
fn the_regular_path_names_keywords_and_digits() {
    assert_child_run(ChildRun::passing(TestName("regular_rows::case_1_type_")));
    assert_child_run(ChildRun::passing(TestName("regular_rows::case_2_v_5")));
}

#[test]
fn cross_file_rule_feature_collision_keeps_feature_level_names() {
    for case in [
        TestName("outline_case_names_scenarios::occupied_scenario_pay"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay_1"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay_2"),
        TestName("outline_case_names_scenarios::billing_late_pay"),
        TestName("outline_case_names_scenarios::billing_late_pay_1"),
    ] {
        assert_child_run(ChildRun::passing(case));
    }
}

#[test]
fn occupied_literal_suffix_outline_keeps_first_free_names() {
    assert_child_run(ChildRun::passing(TestName(
        "outline_case_names_scenarios::occupied_rows::case_2_same",
    )));
    assert_child_run(ChildRun::passing(TestName(
        "outline_case_names_scenarios::occupied_rows::case_3_same_3",
    )));
}

#[test]
fn scenarios_macro_runs_the_case_after_an_empty_row() {
    assert_child_run(ChildRun::passing(TestName(
        "outline_case_names_scenarios::placeholder_running_rows::case_2_alpha_pro",
    )));
}

/// Assert a forced failure reports `case` and carries the row's message, while
/// its sibling `sibling` still passes under the same marker.
fn assert_failure_and_sibling(case: TestName, sibling: TestName) {
    let failing = ChildRun::with_marker(case, Verdict::Failed, "broken");
    let output = run_libtest(
        &["--exact", failing.case.as_libtest_filter(), "--nocapture"],
        failing.failure_label,
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!("test {} ... FAILED", failing.case)),
        "libtest should report the failing case; stdout: {stdout}",
    );
    assert!(
        !output.status.success(),
        "the failing case should exit non-zero; stdout: {stdout}",
    );
    let combined = child_output(&output);
    assert!(
        combined.contains("intentional failure for row `broken`"),
        "the failing row's message should reach the child output; output: {combined}",
    );

    assert_child_run(ChildRun::with_marker(sibling, Verdict::Passed, "broken"));
}

#[test]
fn a_failing_scenario_case_reports_its_row_name() {
    assert_failure_and_sibling(
        TestName("failure_rows::case_2_broken"),
        TestName("failure_rows::case_1_fine"),
    );
}

#[test]
fn a_failing_scenarios_case_reports_its_row_name() {
    assert_failure_and_sibling(
        TestName("outline_case_names_failure_scenarios::failure_a_row_checks::case_2_broken"),
        TestName("outline_case_names_failure_scenarios::failure_a_row_checks::case_1_fine"),
    );
}
