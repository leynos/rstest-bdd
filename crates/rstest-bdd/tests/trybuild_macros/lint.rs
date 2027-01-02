//! Lint UI cases for the generated step and registry code.
//!
//! Each case runs `cargo clippy` for one bin in the dedicated UI-lint target
//! directory that `preparation::ui_clippy` prepares. The command shape is
//! shared with the preparation so the two warm the same graph.

use std::io;

use rstest_bdd_harness::nested_cargo;

use super::preparation;

/// Run every lint UI case.
pub(super) fn run_lint_ui_tests() -> io::Result<()> {
    let cases = [
        (
            "harness_extractor_lint_clean",
            &[
                "-D",
                "warnings",
                "-D",
                "clippy::pedantic",
                "-D",
                "rust_2018_idioms",
            ][..],
        ),
        (
            "scenario_unused_fixture_param",
            &["-D", "unused_variables"][..],
        ),
        (
            "scenario_underscore_fixture_param",
            &["-D", "clippy::used_underscore_binding"][..],
        ),
        ("step_return_dispatch_lint_clean", &["-D", "warnings"][..]),
        ("registry_lookup_api", &["-D", "warnings"][..]),
        ("registry_lookup_projection", &["-D", "warnings"][..]),
    ];

    for (bin, lint_args) in cases {
        run_lint_ui_case(bin, lint_args)?;
    }
    run_lint_ui_case_expecting(
        "harness_extractor_lint_negative_control",
        &["-D", "warnings", "-D", "clippy::pedantic"],
        "clippy::needless_pass_by_value",
    )?;

    Ok(())
}

fn run_lint_ui_case(bin: &str, lint_args: &[&str]) -> io::Result<()> {
    // Keep lint runs isolated from the workspace target directory to avoid
    // artefact/cache conflicts and cross-test contamination; this makes
    // per-bin `cargo clippy` checks deterministic. The command shape is
    // shared with preparation so the two warm the same graph, and the run is
    // bounded like the preparation so a stalled Clippy cannot hang the suite.
    let mut command = preparation::ui_clippy_command(bin)?;
    command.arg("--").args(lint_args);
    let capture = nested_cargo::run_bounded_capture(
        &mut command,
        nested_cargo::PREPARATION_COMMAND_TIMEOUT,
        usize::MAX,
    )?;

    if !capture.child().succeeded() {
        let stdout = String::from_utf8_lossy(capture.stdout().bytes());
        let stderr = String::from_utf8_lossy(capture.stderr().bytes());
        panic!(
            "cargo clippy failed for {bin}\nchild: {}\nstdout ({}):\n{}\nstderr ({}):\n{}",
            capture.child(),
            capture.stdout().terminal_description(),
            stdout,
            capture.stderr().terminal_description(),
            stderr,
        );
    }

    Ok(())
}

/// Run one `cargo clippy` case that must fail for `expected_lint`.
///
/// The command shape is [`preparation::ui_clippy_command`], the same one the
/// lint-clean cases use and the preparation warms, so a control cannot pass by
/// compiling a different graph.
///
/// # Errors
///
/// Returns an error when Clippy succeeds, when it fails without naming
/// `expected_lint`, or when the command cannot be run.
fn run_lint_ui_case_expecting(
    bin: &str,
    lint_args: &[&str],
    expected_lint: &str,
) -> io::Result<()> {
    let mut command = preparation::ui_clippy_command(bin)?;
    command.arg("--").args(lint_args);
    let capture = nested_cargo::run_bounded_capture(
        &mut command,
        nested_cargo::PREPARATION_COMMAND_TIMEOUT,
        usize::MAX,
    )?;

    if capture.child().succeeded() {
        return Err(io::Error::other(format!(
            "cargo clippy passed for {bin}, but the case must fail for {expected_lint}"
        )));
    }
    let Some(stderr_bytes) = capture.stderr().complete_bytes() else {
        return Err(io::Error::other(format!(
            "cargo clippy failed for {bin} with incomplete stderr ({}) without naming {expected_lint}",
            capture.stderr().terminal_description(),
        )));
    };
    let stderr = String::from_utf8_lossy(stderr_bytes);
    if !stderr.contains(expected_lint) {
        return Err(io::Error::other(format!(
            "cargo clippy failed for {bin} without naming {expected_lint}\nstderr:\n{stderr}"
        )));
    }
    Ok(())
}
