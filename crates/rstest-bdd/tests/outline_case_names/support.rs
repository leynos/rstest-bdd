//! Child-process test runner helpers for the outline case-name fixture.
//!
//! The root module defines the generated tests and steps; this support module
//! re-runs the same integration binary with `--list` and `--exact` to observe
//! the names and verdicts at the libtest boundary.

use std::{
    fmt::Display,
    path::PathBuf,
    process::{Command, Output},
    time::Duration,
};

use rstest_bdd_harness::nested_cargo;

use super::{FAILURE_MARKER, SCENARIO_TAG_MARKER};

/// A generated Rust test path, such as `placeholder_all::case_1_alpha_basic`.
#[derive(Clone, Copy)]
pub(super) struct TestName(pub(super) &'static str);

impl TestName {
    /// The libtest path this name selects.
    pub(super) fn as_libtest_filter(self) -> &'static str { self.0 }
}

impl Display for TestName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

/// The expected outcome of running one generated case in a child process.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    /// libtest reported `ok` and a one-passed summary.
    Passed,
    /// libtest reported `FAILED` and a one-failed summary.
    Failed,
}

/// The arguments the child test binary runs under.
#[derive(Clone, Copy)]
pub(super) struct ChildRun {
    /// The case the child executes.
    pub(super) case: TestName,
    /// The expected libtest verdict.
    pub(super) verdict: Verdict,
    /// The row label to inject as the forced-failure marker, if any.
    pub(super) failure_label: Option<&'static str>,
    /// The scenario tag the selected test must execute, if checked.
    pub(super) scenario_tag: Option<&'static str>,
}

impl ChildRun {
    /// Run one passing case without forcing any failure.
    pub(super) const fn passing(case: TestName) -> Self {
        Self {
            case,
            verdict: Verdict::Passed,
            failure_label: None,
            scenario_tag: None,
        }
    }

    /// Run one passing case that must execute `scenario_tag`'s scenario.
    pub(super) const fn tagged(case: TestName, scenario_tag: &'static str) -> Self {
        Self {
            case,
            verdict: Verdict::Passed,
            failure_label: None,
            scenario_tag: Some(scenario_tag),
        }
    }

    /// Run one case with the failure marker set to `failure_label`.
    pub(super) const fn with_marker(
        case: TestName,
        verdict: Verdict,
        failure_label: &'static str,
    ) -> Self {
        Self {
            case,
            verdict,
            failure_label: Some(failure_label),
            scenario_tag: None,
        }
    }
}

/// Path to this integration-test binary.
fn test_binary() -> PathBuf {
    let Ok(path) = std::env::current_exe() else {
        panic!("the test binary path should be available");
    };
    path
}

/// Wall-clock bound for one child libtest run.
const CHILD_RUN_TIMEOUT: Duration = Duration::from_secs(60);

/// Run this test binary with the supplied libtest arguments.
fn run_libtest(
    arguments: &[&str],
    failure_label: Option<&'static str>,
    scenario_tag: Option<&'static str>,
) -> Output {
    let mut command = Command::new(test_binary());
    command.args(arguments);
    if let Some(label) = failure_label {
        command.env(FAILURE_MARKER, label);
    }
    if let Some(tag) = scenario_tag {
        command.env(SCENARIO_TAG_MARKER, tag);
    }
    let Ok(output) = nested_cargo::run_bounded_with_timeout(&mut command, CHILD_RUN_TIMEOUT) else {
        panic!("the test binary should start and finish within {CHILD_RUN_TIMEOUT:?}");
    };
    output
}

/// The test names libtest reports for this binary.
pub(super) fn listed_tests() -> Vec<String> {
    let output = run_libtest(&["--list"], None, None);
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
pub(super) fn is_listed(names: &[String], case: TestName) -> bool {
    names.iter().any(|name| name == case.0)
}

/// The combined stdout and stderr of a finished child.
fn child_output(output: &Output) -> String {
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    combined
}

/// Run one case through `ChildRun` and assert its libtest verdict.
pub(super) fn assert_child_run(run: ChildRun) {
    let name = run.case.as_libtest_filter();
    let output = run_libtest(
        &["--exact", name, "--nocapture"],
        run.failure_label,
        run.scenario_tag,
    );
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
    if let Some(tag) = run.scenario_tag {
        let combined = child_output(&output);
        let marker = format!("RSTEST_BDD_SCENARIO_TAG_RAN: {tag}");
        assert!(
            combined.contains(&marker),
            "the selected test must execute scenario tag `{tag}`; output: {combined}",
        );
    }
}

/// Assert a forced failure reports `case` and carries the row's message, while
/// its sibling `sibling` still passes under the same marker.
pub(super) fn assert_failure_and_sibling(case: TestName, sibling: TestName) {
    let failing = ChildRun::with_marker(case, Verdict::Failed, "broken");
    let output = run_libtest(
        &["--exact", failing.case.as_libtest_filter(), "--nocapture"],
        failing.failure_label,
        failing.scenario_tag,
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
