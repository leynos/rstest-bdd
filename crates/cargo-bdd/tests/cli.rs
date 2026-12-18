//! Basic smoke tests for the cargo-bdd subcommand.
//!
//! Before the timed suite, `make prepare-cargo-fixtures` selects the ignored
//! `prepare_nested_fixture` test to compile the `tests/fixtures/minimal` test
//! targets without running them. Both paths use `fixture_env` and
//! `rstest_bdd_harness::nested_cargo`. Preparation sends incidental profiles
//! to `ProfileDestination::ChildScratch`, while the CLI uses
//! `ProfileDestination::Caller` so coverage includes its execution.

use std::{env, path::PathBuf, process::ExitStatus, str};

use assert_cmd::Command;
use eyre::{Context, Result};
use rstest_bdd_harness::{
    binary_test_support::{BinaryName, locate_or_build_binary},
    nested_cargo,
};
use serde::Deserialize;
use serial_test::serial;

#[derive(Debug, Deserialize)]
struct SkippedDefinition {
    keyword: String,
    pattern: String,
    file: String,
    line: u32,
}

#[derive(Debug, Deserialize)]
struct SkipReport {
    feature: String,
    scenario: String,
    line: u32,
    tags: Vec<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    step: Option<SkippedDefinition>,
}

/// Both preparation and the CLI must build in the same fixture workspace.
fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/minimal")
}

/// Keep the caller's coverage target when present and the CLI fallback otherwise.
fn fixture_env(destination: nested_cargo::ProfileDestination) -> nested_cargo::NestedCargoEnv {
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cargo-bdd-cli");
    nested_cargo::build_child_env(&fallback, destination)
}

/// Compile both targets discovered by the CLI without executing either one.
#[test]
#[serial]
#[ignore = "run by make prepare-cargo-fixtures before the timed suite"]
fn prepare_nested_fixture() -> Result<()> {
    let env = fixture_env(nested_cargo::ProfileDestination::ChildScratch);
    let status = nested_cargo::cargo_command(&env, &fixture_dir())
        .args([
            "test",
            "--locked",
            "--offline",
            "--no-run",
            "--all-features",
            "--tests",
        ])
        .status()?;
    eyre::ensure!(
        status.success(),
        "CLI fixture preparation failed with {status}"
    );
    Ok(())
}

/// Execute cargo-bdd with the given arguments and return the raw output.
fn run_cargo_bdd_raw(args: &[&str]) -> Result<std::process::Output> {
    // Keep the CLI itself in the coverage report. Its nested Cargo process
    // redirects incidental profiles to ChildScratch, just as preparation does.
    let child_env = fixture_env(nested_cargo::ProfileDestination::Caller);
    let program = locate_or_build_cargo_bdd_command()?;
    let mut cmd = nested_cargo::filtered_command(
        std::path::Path::new(program.get_program()),
        &child_env,
        &fixture_dir(),
    );
    cmd.args(args);
    Ok(cmd.output()?)
}

fn locate_or_build_cargo_bdd_command() -> Result<Command> {
    let root = workspace_root();
    locate_or_build_binary(
        &root.join("Cargo.toml"),
        &root,
        BinaryName::new("cargo-bdd"),
    )
    .map(Command::from_std)
    .map_err(|e| eyre::eyre!(e))
}

fn workspace_root() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..") }

fn run_cargo_bdd_captured(args: &[&str]) -> Result<(ExitStatus, String, String)> {
    let output = run_cargo_bdd_raw(args)?;
    let args_debug = args.join(" ");
    let status = output.status;
    let stdout = str::from_utf8(&output.stdout).wrap_err_with(|| {
        format!(
            "`cargo bdd` emitted invalid UTF-8 to stdout (args: [{args_debug}], status: {status})"
        )
    })?;
    let stderr = str::from_utf8(&output.stderr).wrap_err_with(|| {
        format!(
            "`cargo bdd` emitted invalid UTF-8 to stderr (args: [{args_debug}], status: {status})"
        )
    })?;
    Ok((status, stdout.to_owned(), stderr.to_owned()))
}

fn run_cargo_bdd(args: &[&str]) -> Result<String> {
    let args_debug = args.join(" ");
    let (status, stdout, _stderr) = run_cargo_bdd_captured(args)?;
    assert!(
        status.success(),
        "`cargo bdd` should succeed (args: [{args_debug}], status: {status})"
    );
    Ok(stdout)
}

fn run_cargo_bdd_failure(args: &[&str]) -> Result<String> {
    let args_debug = args.join(" ");
    let (status, _stdout, stderr) = run_cargo_bdd_captured(args)?;
    assert!(
        !status.success(),
        "`cargo bdd` should fail for invalid arguments (args: [{args_debug}], status: {status})"
    );
    Ok(stderr)
}

fn run_cargo_bdd_steps() -> Result<String> { run_cargo_bdd(&["steps"]) }

#[test]
#[serial]
fn list_steps_runs() {
    let stdout = run_cargo_bdd_steps().expect("test setup should succeed");
    assert!(
        !stdout.is_empty(),
        "Expected non-empty output from steps command",
    );
}

#[test]
#[serial]
fn steps_skips_test_binaries_without_dump_steps_support() {
    let stdout = run_cargo_bdd_steps().expect("test setup should succeed");
    assert!(
        stdout.contains("fixture bypassed step"),
        "supported test targets should still be reported: {stdout}"
    );
    assert!(
        !stdout.contains("ordinary test target has no registry dump"),
        "unsupported test targets must not contribute fallback registry output: {stdout}"
    );
}

#[test]
#[serial]
fn steps_output_includes_skipped_statuses() {
    let stdout = run_cargo_bdd_steps().expect("test setup should succeed");
    assert!(
        stdout.contains("skipped tests/features/diagnostics.fixture :: fixture skipped scenario"),
        "expected skipped scenario heading in cargo bdd output: {stdout}"
    );
    assert!(
        stdout.contains("fixture skip message"),
        "expected skip message to appear in cargo bdd output: {stdout}"
    );
}

#[test]
#[serial]
fn steps_output_marks_forced_failure_skips() {
    let stdout = run_cargo_bdd_steps().expect("test setup should succeed");
    assert!(
        stdout.contains("[forced failure]"),
        "expected forced failure annotation in cargo bdd output: {stdout}",
    );
    assert!(
        stdout.contains("fixture forced failure skip"),
        "expected forced failure skip scenario heading in cargo bdd output: {stdout}",
    );
    assert!(
        stdout.contains("fixture forced skip"),
        "expected forced skip message in cargo bdd output: {stdout}",
    );
}

#[test]
#[serial]
fn skipped_subcommand_includes_reasons_and_lines() {
    let stdout = run_cargo_bdd(&["skipped", "--reasons"]).expect("test setup should succeed");
    assert!(
        stdout.contains("tests/features/diagnostics.fixture:7"),
        "skipped output should include feature location",
    );
    assert!(
        stdout.contains("fixture skip message"),
        "skip reason should appear in skipped output",
    );
    assert!(stdout.contains("[forced failure]"));
}

#[test]
#[serial]
fn skipped_subcommand_emits_json() {
    let stdout = run_cargo_bdd(&["skipped", "--json"]).expect("test setup should succeed");
    let entries: Vec<SkipReport> =
        serde_json::from_str(&stdout).expect("test setup should succeed");
    let fixture_entry = entries
        .iter()
        .find(|entry| entry.scenario == "fixture skipped scenario")
        .ok_or_else(|| eyre::eyre!("expected fixture skipped scenario entry"))
        .expect("test setup should succeed");
    assert_eq!(fixture_entry.feature, "tests/features/diagnostics.fixture",);
    assert_eq!(
        fixture_entry.reason.as_deref(),
        Some("fixture skip message"),
    );
    assert!(fixture_entry.line > 0, "expected a 1-based line number");
    assert_eq!(
        fixture_entry.tags,
        vec!["@allow_skipped".to_owned()],
        "expected fixture skipped scenario tags to be preserved"
    );
}

#[test]
#[serial]
fn steps_skipped_outputs_bypassed_definitions() {
    let stdout = run_cargo_bdd(&["steps", "--skipped"]).expect("test setup should succeed");
    assert!(stdout.contains("fixture bypassed step"));
    assert!(stdout.contains("fixture skip message"));
}

#[test]
#[serial]
fn steps_skipped_emits_json() {
    let stdout =
        run_cargo_bdd(&["steps", "--skipped", "--json"]).expect("test setup should succeed");
    let entries: Vec<SkipReport> =
        serde_json::from_str(&stdout).expect("test setup should succeed");
    let forced_entry = entries
        .iter()
        .find(|entry| entry.scenario == "fixture forced failure skip")
        .ok_or_else(|| eyre::eyre!("expected forced failure skip entry"))
        .expect("test setup should succeed");
    assert_eq!(forced_entry.reason.as_deref(), Some("fixture forced skip"),);
    assert!(
        forced_entry.step.is_some(),
        "bypassed steps should include step info"
    );
    let Some(step) = forced_entry.step.as_ref() else {
        unreachable!("assertion above ensures step is present");
    };
    assert_eq!(step.keyword, "Then");
    assert_eq!(step.pattern, "fixture forced bypass");
    assert!(
        step.file.contains("diagnostics_fixture.rs"),
        "expected step file path to include diagnostics_fixture.rs, got: {}",
        step.file
    );
    assert!(
        step.line > 0,
        "expected bypassed step to include a line number"
    );
}

#[test]
#[serial]
fn steps_json_requires_skipped_flag() {
    let stderr = run_cargo_bdd_failure(&["steps", "--json"]).expect("test setup should succeed");
    assert!(
        stderr.contains("--json") && stderr.contains("--skipped"),
        "error should mention --json requires --skipped: {stderr}"
    );
}
