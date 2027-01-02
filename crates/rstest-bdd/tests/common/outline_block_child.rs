//! Child-process helpers for block-local Examples behaviour tests.
//!
//! Generated cases are observed at the libtest boundary: `--list` pins the
//! exact number and names of emitted cases, and `--exact` runs one case while
//! an environment marker makes the scenario steps assert that exact row.

use std::{
    process::{Command, Output},
    time::Duration,
};

use camino::Utf8PathBuf;
use rstest_bdd_harness::nested_cargo;

/// Environment variable carrying the stock pair one child case must observe.
pub(crate) const EXPECTED_PAIR_ENV: &str = "RSTEST_BDD_EXPECTED_STOCK_PAIR";

/// Wall-clock bound for one child libtest invocation.
const CHILD_RUN_TIMEOUT: Duration = Duration::from_secs(60);

/// Path to this integration-test binary.
///
/// A non-UTF-8 path on the host is the caller's platform detail, so the UTF-8
/// view is taken once here and the raw `Path` boundary is left to `Command`.
fn test_binary() -> Utf8PathBuf {
    let Ok(path) = std::env::current_exe() else {
        panic!("the test binary path should be available");
    };
    let Ok(utf8) = Utf8PathBuf::from_path_buf(path) else {
        panic!("the test binary path should be valid UTF-8");
    };
    utf8
}

/// Run this test binary with libtest arguments and an optional expected pair.
fn run_libtest(arguments: &[&str], expected_pair: Option<&str>) -> Output {
    let mut command = Command::new(test_binary().as_std_path());
    command.args(arguments);
    if let Some(pair) = expected_pair {
        command.env(EXPECTED_PAIR_ENV, pair);
    }
    let Ok(output) = nested_cargo::run_bounded_with_timeout(&mut command, CHILD_RUN_TIMEOUT) else {
        panic!("child test binary should finish within {CHILD_RUN_TIMEOUT:?}");
    };
    output
}

/// Every test name libtest lists for this binary.
pub(crate) fn listed_tests() -> Vec<String> {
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

/// Assert the exact generated case names under one test path prefix.
pub(crate) fn assert_exact_cases(listed: &[String], test_path: &str, expected: &[&str]) {
    let prefix = format!("{test_path}::case_");
    let mut actual: Vec<String> = listed
        .iter()
        .filter(|name| name.starts_with(&prefix))
        .cloned()
        .collect();
    actual.sort();
    let mut expected: Vec<String> = expected
        .iter()
        .map(|name| format!("{test_path}::{name}"))
        .collect();
    expected.sort();
    assert_eq!(
        actual, expected,
        "generated cases under `{test_path}` should match exactly",
    );
}

/// Run one generated case in a child process and assert its pass verdict.
pub(crate) fn assert_case_passes(case_name: &str, expected_pair: Option<&str>) {
    let output = run_libtest(&["--exact", case_name, "--nocapture"], expected_pair);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout.contains(&format!("test {case_name} ... ok")),
        "libtest should report `test {case_name} ... ok`; stdout: {stdout}; stderr: {stderr}",
    );
    assert!(
        stdout.contains("1 passed;"),
        "libtest should report exactly one passed test; stdout: {stdout}; stderr: {stderr}",
    );
    assert!(
        output.status.success(),
        "the child case should exit successfully; stderr: {stderr}",
    );
}
