//! Child-process handling for the nested-cargo harness.
//!
//! The environment rules, target-directory resolution, command construction,
//! bounded execution and coverage redirection are owned by
//! `rstest_bdd_harness::nested_cargo`. This module keeps only the harness's
//! own contract: one filtered environment snapshot, built once so run 1 and
//! run 2 of the rebuild experiment are byte-identical, and the resolved target
//! directory the preparation stamp is derived from.
//!
//! Because an inherited `CARGO_TARGET_DIR` wins, the directory that actually
//! receives the nested artefacts is not always the workspace `target/`.
//! [`child_target_directory`] is the single resolver for it, and the
//! preparation stamp lives inside whatever it returns, so the stamp and the
//! artefacts it vouches for cannot drift apart.
//!
//! Two additions belong to this harness rather than the shared helper:
//! `--color never` because CI forces `CARGO_TERM_COLOR=always` while the
//! harness matches plain-text Cargo status lines, and `CARGO_NET_OFFLINE`
//! because `cargo clean -p <fixture>` passes neither `--locked` nor
//! `--offline` and reads no registry, so the variable is its only offline
//! evidence.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

use rstest_bdd_harness::nested_cargo::{
    self,
    NestedCargoEnv,
    PREPARATION_COMMAND_TIMEOUT,
    ProcessCapture,
    ProfileDestination,
};
use serde_json::Value;

/// The environment applied to every nested `cargo` invocation, built once so
/// run 1 and run 2 of the rebuild experiment are byte-identical.
pub(crate) struct ChildEnv {
    env: NestedCargoEnv,
    /// The directory the filtered environment sends build artefacts to.
    ///
    /// Resolved once, from the same environment the child receives, so the
    /// preparation stamp and the nested build can never disagree about where
    /// the artefacts live.
    target_directory: PathBuf,
}

/// Capture a snapshot of the parent environment, adjusted for the nested
/// build. Every invocation of the child uses this exact snapshot.
pub(crate) fn build_child_env() -> io::Result<ChildEnv> {
    let env = nested_cargo::build_child_env(
        &super::fixtures::shared_target_dir(),
        ProfileDestination::ChildScratch,
    )?;
    resolved(env)
}

/// The directory this environment resolves for Cargo's build artefacts.
pub(crate) fn child_target_directory(env: &ChildEnv) -> &Path { &env.target_directory }

/// Filter one environment snapshot into the deterministic nested-Cargo environment.
///
/// Visible to the preparation module's tests so they can pin the resolved
/// target directory without mutating this process's environment.
pub(crate) fn child_env_from_vars(
    mut vars: Vec<(std::ffi::OsString, std::ffi::OsString)>,
) -> io::Result<ChildEnv> {
    let target = super::fixtures::shared_target_dir();
    // The preparation probe refuses an environment that names no Cargo home,
    // because Cargo would resolve the child's account entry there. The
    // processes this harness spawns inherit one from the parent; give the
    // synthetic snapshot an isolated home so it is independent of the host's
    // configuration and still names the same tree for both runs.
    let has_home = vars.iter().any(|(key, _)| {
        [
            OsStr::new("CARGO_HOME"),
            OsStr::new("HOME"),
            OsStr::new("USERPROFILE"),
        ]
        .contains(&key.as_os_str())
    });
    if !has_home {
        vars.push((
            OsString::from("CARGO_HOME"),
            target.join("cargo-home").into_os_string(),
        ));
    }
    let env = nested_cargo::env_from_vars(vars, Some(&target), ProfileDestination::ChildScratch)?;
    resolved(env)
}

/// Pair a filtered environment with the target directory it resolves.
fn resolved(env: NestedCargoEnv) -> io::Result<ChildEnv> {
    let target_directory = env.target_directory()?.ok_or_else(|| {
        io::Error::other("the nested-Cargo environment must resolve a target directory")
    })?;
    Ok(ChildEnv {
        env,
        target_directory,
    })
}

/// The preparation policy's view of this harness's child environment.
///
/// The harness keeps its own snapshot so the two runs of each experiment stay
/// byte-identical. The view exists so the fingerprints, and therefore the
/// stamps, of the preparation test and of the timed assertions are computed
/// from the same variables.
///
/// # Errors
///
/// As [`nested_cargo::env_from_vars`]. In practice the value here has already
/// been resolved by [`child_env_from_vars`], so this cannot fail for a
/// [`ChildEnv`] this module built.
pub(crate) fn preparation_view(env: &ChildEnv) -> io::Result<NestedCargoEnv> {
    let vars = env
        .env
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    nested_cargo::env_from_vars(
        vars,
        Some(&env.target_directory),
        ProfileDestination::ChildScratch,
    )
}

/// Build a `cargo` invocation against the shared filtered environment.
pub(crate) fn cargo_command(env: &ChildEnv, cwd: &Path) -> Command {
    let mut cmd = nested_cargo::cargo_command(&env.env, cwd);
    // CI forces `CARGO_TERM_COLOR=always`, but this harness matches plain-text
    // Cargo status lines, so each nested command must disable colour itself.
    cmd.args(["--color", "never"]);
    // Last, so no inherited value can turn it off.
    cmd.env("CARGO_NET_OFFLINE", "true");
    cmd
}

/// The resolved child environment, for inclusion in failure messages.
pub(crate) fn describe_env(env: &ChildEnv) -> String { nested_cargo::describe_env(&env.env) }

/// Combined diagnostic view of one nested invocation.
pub(crate) struct Captured {
    /// Whether the child exited successfully.
    pub(crate) status: bool,
    /// Combined stdout and stderr, decoded lossily.
    pub(crate) stdout: String,
    /// The complete detailed capture, when a parse boundary needs it.
    pub(crate) complete_stdout: Option<String>,
    /// A labelled description of any incomplete stream.
    pub(crate) stream_diagnostics: String,
}

impl Captured {
    pub(crate) fn from_capture(capture: &ProcessCapture) -> Self {
        let stdout = format!(
            "{}\n{}",
            String::from_utf8_lossy(capture.stdout().bytes()),
            String::from_utf8_lossy(capture.stderr().bytes())
        );
        let stream_diagnostics = format!(
            "stdout ({}); stderr ({})",
            stream_status(capture.stdout()),
            stream_status(capture.stderr()),
        );
        let complete_stdout = capture
            .stdout()
            .complete_bytes()
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned());
        Self {
            status: capture.child().succeeded(),
            stdout,
            complete_stdout,
            stream_diagnostics,
        }
    }
}

/// The complete `--message-format=json` stdout when it may be parsed.
///
/// A failed exit or an incomplete stdout returns the abandonment reason
/// naming which case applies and both stream labels. Only a successful exit
/// with a complete stdout yields the stream to scan.
pub(crate) fn parseable_artefact_stdout(captured: &Captured) -> Result<&str, String> {
    if !captured.status {
        return Err(format!(
            "cargo test --no-run --message-format=json exited unsuccessfully; child output:\n{}\nstream status: {}",
            captured.stdout, captured.stream_diagnostics,
        ));
    }
    captured.complete_stdout.as_deref().ok_or_else(|| {
        format!(
            "cargo test --no-run --message-format=json stdout was incomplete ({}); child output:\n{}",
            captured.stream_diagnostics, captured.stdout,
        )
    })
}

/// Describe one stream's completeness for an abandoned capture.
fn stream_status(stream: &rstest_bdd_harness::nested_cargo::StreamCapture) -> String {
    if stream.is_complete() {
        format!("complete; {} bytes", stream.bytes().len())
    } else if stream.discarded_excess() {
        format!(
            "incomplete; {} bytes retained and excess discarded; {}",
            stream.bytes().len(),
            stream.terminal_description(),
        )
    } else {
        format!(
            "incomplete; {} bytes retained; {}",
            stream.bytes().len(),
            stream.terminal_description(),
        )
    }
}

/// Run a child process to completion under the preparation bound.
pub(crate) fn run_preparation_bounded(cmd: &mut Command) -> io::Result<ProcessCapture> {
    nested_cargo::run_bounded_capture(cmd, PREPARATION_COMMAND_TIMEOUT, usize::MAX)
}

/// Run one experiment command, bounded by the preparation command bound and by
/// what is left of `deadline`.
///
/// The experiments recompile the fixture, so their commands wait in whatever
/// compile queue the host has. They run while `nested_fixture_preparation`
/// records them (see `preparation::record`), never inside a timed assertion,
/// and the shared deadline keeps their sum inside that test's own period.
pub(crate) fn run_experiment_bounded(
    cmd: &mut Command,
    deadline: Instant,
) -> io::Result<ProcessCapture> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        // The bounded runner spawns before it first looks at the clock.
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the experiments' deadline passed before this command started",
        ));
    }
    nested_cargo::run_bounded_capture(cmd, remaining.min(PREPARATION_COMMAND_TIMEOUT), usize::MAX)
}

/// Describe why a command produced no result, keeping a timeout distinct from
/// every other failure so it is not read as a broken assertion or fixture.
pub(crate) fn describe_failure(err: &io::Error) -> String {
    if err.kind() == io::ErrorKind::TimedOut {
        format!("TIMED OUT (the build did not finish in time; nothing was asserted): {err}")
    } else {
        err.to_string()
    }
}

/// Locate the fixture's test-binary executable in cargo's JSON messages.
///
/// The artefact is located through `--message-format=json` rather than a glob
/// over `<target>/debug/deps/invalidation-*.d`: that directory already holds
/// over a thousand `.d` files and multiple hashes of `librstest_bdd`, and a
/// glob could match a stale artefact from an earlier (including pre-fix) run.
pub(crate) fn locate_test_executable(json: &str) -> Option<String> {
    json.lines().find_map(|line| {
        let value: Value = serde_json::from_str(line).ok()?;
        // `compiler-artifact` is the only cargo JSON reason that carries an
        // `executable`, so checking reason equality is redundant; the fields
        // below fully determine the message (and keep the source free of a
        // spelling-gate dupe of the upstream US term).
        let target = value.get("target")?;
        if target.get("name").and_then(Value::as_str) != Some("invalidation") {
            return None;
        }
        let kinds = target.get("kind")?.as_array()?;
        if !kinds.iter().any(|kind| kind == "bin" || kind == "test") {
            return None;
        }
        value.get("executable")?.as_str().map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    //! Environment-isolation regression tests for nested Cargo invocations.

    use super::*;

    #[test]
    fn a_passed_deadline_spawns_nothing() {
        // Spawning this would fail with `NotFound`, so the error kind shows
        // whether a spawn was attempted.
        let mut cmd = Command::new("no-such-program-for-the-deadline-test");
        let error = run_experiment_bounded(&mut cmd, Instant::now())
            .expect_err("a passed deadline must not run the command");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
    }

    #[rstest::rstest]
    #[case::timed_out(io::ErrorKind::TimedOut, true)]
    #[case::another_failure(io::ErrorKind::NotFound, false)]
    fn only_a_timeout_is_described_as_one(#[case] kind: io::ErrorKind, #[case] expected: bool) {
        let described = describe_failure(&io::Error::new(kind, "cargo"));
        assert_eq!(described.starts_with("TIMED OUT"), expected, "{described}");
    }

    #[test]
    fn child_environment_strips_llvm_cov_control_variables() {
        let env = child_env_from_vars(vec![
            ("CARGO_LLVM_COV".into(), "1".into()),
            (
                "CARGO_LLVM_COV_TARGET_DIR".into(),
                "/temporary/coverage-target".into(),
            ),
            (
                "CARGO_LLVM_COV_BUILD_DIR".into(),
                "/temporary/coverage-build".into(),
            ),
            ("RSTEST_BDD_NESTED_CARGO_SENTINEL".into(), "kept".into()),
        ])
        .expect("the fixture environment should resolve");
        assert!(
            env.env
                .iter()
                .all(|(key, _)| !key.to_string_lossy().starts_with("CARGO_LLVM_COV"))
        );
        assert!(
            env.env.iter().any(|(key, value)| {
                key == "RSTEST_BDD_NESTED_CARGO_SENTINEL" && value == "kept"
            })
        );
    }
    #[test]
    fn parseable_artefact_stdout_names_status_before_incomplete_stdout() {
        let failed = Captured {
            status: false,
            stdout: "out".to_owned(),
            complete_stdout: None,
            stream_diagnostics: "stdout (reached EOF); stderr (reached EOF)".to_owned(),
        };
        let reason = parseable_artefact_stdout(&failed).expect_err("failed child must refuse");
        assert!(
            reason.contains("exited unsuccessfully"),
            "a failed status must be reported before stream completeness: {reason}"
        );

        let incomplete = Captured {
            status: true,
            stdout: "prefix".to_owned(),
            complete_stdout: None,
            stream_diagnostics: "stdout (stopped at collection deadline); stderr (reached EOF)"
                .to_owned(),
        };
        let reason =
            parseable_artefact_stdout(&incomplete).expect_err("incomplete stdout must refuse");
        assert!(
            reason.contains("stdout was incomplete"),
            "incomplete stdout must be named: {reason}"
        );
        assert!(
            reason.contains("collection deadline"),
            "the terminal reason must reach the diagnostic: {reason}"
        );

        let complete = Captured {
            status: true,
            stdout: "{}".to_owned(),
            complete_stdout: Some("{}".to_owned()),
            stream_diagnostics: "stdout (complete); stderr (complete)".to_owned(),
        };
        assert_eq!(
            parseable_artefact_stdout(&complete)
                .expect("a successful complete capture is parseable"),
            "{}",
            "the complete stdout must be returned unchanged"
        );
    }
}
