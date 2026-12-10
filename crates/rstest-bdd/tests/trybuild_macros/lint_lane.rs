//! The Clippy lane's expected-failure form.
//!
//! The existing cases prove a fixture is lint-clean. The harness-extractor
//! lane also needs the opposite: a permanent control that must fail for one
//! named lint, so a green lane cannot be green because the lint never ran.

use std::io;

use super::preparation;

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
pub(super) fn run_lint_ui_case_expecting(
    bin: &str,
    lint_args: &[&str],
    expected_lint: &str,
) -> io::Result<()> {
    let output = preparation::ui_clippy_command(bin)?
        .arg("--")
        .args(lint_args)
        .output()?;

    if output.status.success() {
        return Err(io::Error::other(format!(
            "cargo clippy passed for {bin}, but the case must fail for {expected_lint}"
        )));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.contains(expected_lint) {
        return Err(io::Error::other(format!(
            "cargo clippy failed for {bin} without naming {expected_lint}\nstderr:\n{stderr}"
        )));
    }
    Ok(())
}
