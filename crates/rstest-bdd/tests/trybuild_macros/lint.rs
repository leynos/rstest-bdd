//! Lint UI cases for the generated step and registry code.
//!
//! Each case runs `cargo clippy` for one bin in the dedicated UI-lint target
//! directory that `preparation::ui_clippy` prepares. The command shape is
//! shared with the preparation so the two warm the same graph.

use std::io;

use super::preparation;

/// Run every lint UI case.
pub(super) fn run_lint_ui_tests() -> io::Result<()> {
    let cases = [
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

    Ok(())
}

fn run_lint_ui_case(bin: &str, lint_args: &[&str]) -> io::Result<()> {
    // Keep lint runs isolated from the workspace target directory to avoid
    // artefact/cache conflicts and cross-test contamination; this makes
    // per-bin `cargo clippy` checks deterministic. The command shape is
    // shared with preparation so the two warm the same graph.
    let output = preparation::ui_clippy_command(bin)?
        .arg("--")
        .args(lint_args)
        .output()?;

    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        panic!(
            "cargo clippy failed for {bin}\nstatus: {}\nstdout:\n{}\nstderr:\n{}",
            output.status, stdout, stderr
        );
    }

    Ok(())
}
