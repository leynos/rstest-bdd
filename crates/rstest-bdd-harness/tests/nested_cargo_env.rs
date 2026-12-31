//! Unit tests for the shared nested-Cargo helper.
//!
//! Spawned-process tests are gated to Unix following the convention in
//! `binary_test_support_cargo.rs`; Windows runners cannot reliably spawn the
//! stub commands used here under nextest.

#![cfg(unix)]
use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
    process::Command,
    time::Duration,
};

use rstest_bdd_harness::nested_cargo::{
    CapturedOutput,
    ProfileDestination,
    cargo_command,
    describe_env,
    env_from_vars,
    filtered_command,
    run_bounded,
    run_bounded_with_timeout,
};

#[path = "nested_cargo_env/fixtures.rs"]
mod fixtures;

// Split out to keep this file inside the repository's per-file line budget.
#[path = "nested_cargo_env/tree_kill.rs"]
mod tree_kill;

#[path = "nested_cargo_env/capture.rs"]
mod capture;

use fixtures::{caller_env, cmd_env, scratch_env, vars};

#[test]
fn strips_makeflags_pkg_and_llvm_cov_variables() -> std::io::Result<()> {
    let env = caller_env(vars(&[
        ("CARGO_MAKEFLAGS", "-j4"),
        ("CARGO_PKG_NAME", "outer"),
        ("CARGO_LLVM_COV", "1"),
        ("CARGO_LLVM_COV_TARGET_DIR", "/cov"),
        ("CARGO_LLVM_COV_SHOW_MISSING", "1"),
        ("CARGO_TARGET_DIR", "/shared-target"),
        ("PATH", "/usr/bin"),
    ]))?;
    assert_eq!(
        describe_env(&env),
        "CARGO_TARGET_DIR=/shared-target\nPATH=/usr/bin"
    );
    Ok(())
}

#[test]
fn falls_back_to_caller_target_directory_when_unset() -> std::io::Result<()> {
    let env = caller_env(vars(&[("PATH", "/usr/bin")]))?;
    assert_eq!(
        env.get("CARGO_TARGET_DIR"),
        Some(OsStr::new("/tmp/fallback-target"))
    );
    Ok(())
}

#[test]
#[should_panic(expected = "no CARGO_TARGET_DIR")]
fn panics_without_target_dir_or_fallback() {
    // The call is expected to panic before it can produce a value, so the
    // result is discarded rather than unwrapped: unwrapping would report a
    // missing panic as "the fixture environment should resolve", which is not
    // the failure this test names.
    let _ = env_from_vars(
        vars(&[("PATH", "/usr/bin")]),
        None,
        ProfileDestination::Caller,
    );
}

#[test]
fn keeps_the_caller_profile_for_the_process_under_test() -> std::io::Result<()> {
    let env = caller_env(vars(&[
        ("CARGO_TARGET_DIR", "/shared-target"),
        ("LLVM_PROFILE_FILE", "/cov/parent-%p-%m.profraw"),
    ]))?;
    assert_eq!(
        env.get("LLVM_PROFILE_FILE"),
        Some(OsStr::new("/cov/parent-%p-%m.profraw")),
        "the process under test must report into the caller's coverage run"
    );
    Ok(())
}

#[test]
fn omits_the_profile_file_when_the_caller_has_none() -> std::io::Result<()> {
    let env = caller_env(vars(&[("CARGO_TARGET_DIR", "/shared-target")]))?;
    assert!(!env.contains_key("LLVM_PROFILE_FILE"));
    Ok(())
}

#[test]
fn redirects_inherited_profile_file_to_unique_child_path() -> std::io::Result<()> {
    let env = scratch_env(vars(&[
        ("CARGO_TARGET_DIR", "/shared-target"),
        ("LLVM_PROFILE_FILE", "/cov/parent-%m.profraw"),
    ]))?;
    let redirected = env.get("LLVM_PROFILE_FILE").expect("redirected profile");
    let redirected = redirected.to_string_lossy();
    assert!(
        redirected.starts_with(std::env::temp_dir().to_string_lossy().as_ref()),
        "redirected profile must live in the scratch root: {redirected}"
    );
    assert!(redirected.contains("nested-"));
    assert!(!redirected.contains("/cov/parent"));
    assert!(
        redirected.contains("%p"),
        "profile pattern must stay per-process: {redirected}"
    );
    Ok(())
}

#[test]
fn keeps_parent_profile_file_when_not_inherited() -> std::io::Result<()> {
    let env = scratch_env(vars(&[("CARGO_TARGET_DIR", "/shared-target")]))?;
    assert!(!env.contains_key("LLVM_PROFILE_FILE"));
    Ok(())
}

#[test]
fn redirected_profile_paths_are_unique_per_call() -> std::io::Result<()> {
    let base = vars(&[
        ("CARGO_TARGET_DIR", "/shared-target"),
        ("LLVM_PROFILE_FILE", "/cov/parent.profraw"),
    ]);
    let first = scratch_env(base.clone())?
        .get("LLVM_PROFILE_FILE")
        .expect("first")
        .to_os_string();
    let second = scratch_env(base)?
        .get("LLVM_PROFILE_FILE")
        .expect("second")
        .to_os_string();
    assert_ne!(first, second, "concurrent children need distinct profiles");
    Ok(())
}

#[test]
fn apply_to_replaces_the_whole_child_environment() -> std::io::Result<()> {
    let env = caller_env(vars(&[
        ("CARGO_TARGET_DIR", "/shared-target"),
        ("RUSTFLAGS", "-Dwarnings"),
    ]))?;
    let mut cmd = Command::new("true");
    cmd.env("LEFTOVER", "stale");
    env.apply_to(&mut cmd);
    let recorded: Vec<_> = cmd.get_envs().collect();
    assert!(recorded.contains(&(
        &OsString::from("RUSTFLAGS"),
        Some(&OsString::from("-Dwarnings"))
    )));
    assert!(
        !recorded
            .iter()
            .any(|(key, _)| key == &OsString::from("LEFTOVER"))
    );
    Ok(())
}

#[test]
fn cargo_command_pins_cwd_and_environment() -> std::io::Result<()> {
    let env = caller_env(vars(&[("CARGO_TARGET_DIR", "/shared-target")]))?;
    let cwd = std::env::temp_dir();
    let cmd = cargo_command(&env, &cwd);
    assert_eq!(cmd.get_current_dir(), Some(cwd.as_path()));
    assert_eq!(
        cmd.get_program(),
        OsStr::new(env!("CARGO")),
        "the nested cargo must come from the CARGO compile-time variable"
    );
    assert_eq!(
        cmd_env(&cmd, "CARGO_TARGET_DIR").as_deref(),
        Some(OsStr::new("/shared-target"))
    );
    assert_eq!(cmd_env(&cmd, "CARGO_MAKEFLAGS"), None);
    Ok(())
}

#[test]
fn filtered_command_targets_the_program_and_cwd() -> std::io::Result<()> {
    let env = caller_env(vars(&[("CARGO_TARGET_DIR", "/shared-target")]))?;
    let program = PathBuf::from("/usr/bin/env");
    let cwd = std::env::temp_dir();
    let cmd = filtered_command(&program, &env, &cwd);
    assert_eq!(cmd.get_program(), program.as_os_str());
    assert_eq!(cmd.get_current_dir(), Some(cwd.as_path()));
    assert_eq!(
        cmd_env(&cmd, "CARGO_TARGET_DIR").as_deref(),
        Some(OsStr::new("/shared-target"))
    );
    Ok(())
}

#[test]
fn describe_env_lists_sorted_key_value_pairs() -> std::io::Result<()> {
    let env = caller_env(vars(&[
        ("ZZ_LAST", "1"),
        ("CARGO_TARGET_DIR", "/shared-target"),
        ("AA_FIRST", "0"),
    ]))?;
    let description = describe_env(&env);
    let mut lines = description.lines();
    assert!(
        lines
            .next()
            .expect("sorted env is non-empty")
            .starts_with("AA_FIRST=")
    );
    assert!(
        lines
            .next()
            .expect("sorted env is non-empty")
            .starts_with("CARGO_TARGET_DIR=")
    );
    assert!(
        lines
            .next()
            .expect("sorted env is non-empty")
            .starts_with("ZZ_LAST=")
    );
    assert_eq!(lines.next(), None);
    Ok(())
}

#[test]
fn iter_yields_the_filtered_pairs_in_sorted_order() -> std::io::Result<()> {
    let env = caller_env(vars(&[
        ("ZZ_LAST", "1"),
        ("CARGO_MAKEFLAGS", "-j4"),
        ("CARGO_TARGET_DIR", "/shared-target"),
    ]))?;
    let pairs: Vec<String> = env
        .iter()
        .map(|(key, value)| format!("{}={}", key.to_string_lossy(), value.to_string_lossy()))
        .collect();
    assert_eq!(pairs, ["CARGO_TARGET_DIR=/shared-target", "ZZ_LAST=1"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn captured_output_combines_streams_and_preserves_status() {
    let captured = CapturedOutput {
        status: true,
        stdout: "out".to_owned(),
        stderr: "err".to_owned(),
    };
    assert!(captured.status);
    assert_eq!(captured.combined(), "stdout:\nout\nstderr:\nerr");
    assert_eq!(captured.to_string(), captured.combined());
    let mut failing = Command::new("sh");
    failing.args(["-c", "echo bytes; exit 3"]);
    let raw = run_bounded_with_timeout(&mut failing, Duration::from_secs(10))
        .expect("sh is available on this platform");
    let from_raw = CapturedOutput::from(raw);
    assert!(!from_raw.status);
    assert_eq!(from_raw.stdout, "bytes\n");
    assert_eq!(from_raw.stderr, "");
}

#[cfg(unix)]
#[test]
fn run_bounded_captures_output_and_status() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo nested-out; echo nested-err >&2; exit 0"]);
    let output = run_bounded_with_timeout(&mut cmd, Duration::from_secs(10))
        .expect("sh is available on this platform");
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("nested-out"),
        "stdout must be captured: {:?}",
        output.stdout
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("nested-err"),
        "stderr must be captured: {:?}",
        output.stderr
    );
}

#[cfg(unix)]
#[test]
fn run_bounded_uses_the_default_bound() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo bounded-default"]);
    let output = run_bounded(&mut cmd).expect("sh is available on this platform");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "bounded-default\n");
}

#[cfg(unix)]
#[test]
fn run_bounded_reports_timeout_with_captured_output() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo partial; sleep 30"]);
    let error = run_bounded_with_timeout(&mut cmd, Duration::from_millis(200))
        .expect_err("the child outlives the bound");
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    let message = error.to_string();
    assert!(message.contains("wall-clock bound"), "{message}");
    assert!(
        message.contains("partial"),
        "captured stdout must be attached: {message}"
    );
}

#[cfg(unix)]
#[test]
fn run_bounded_returns_after_killing_a_child_whose_grandchild_holds_the_pipe() {
    // Killing `sh` leaves the `sleep` it started running, and that grandchild
    // inherits stdout and stderr. Waiting for those pipes to reach EOF waits
    // for the grandchild, so an unbounded drain turns a 200 ms bound into a
    // 30 s hang. Observed on a real preparation: the 540 s bound expired at
    // the expected moment, the nested `rustc` kept writing for another five
    // minutes, and the test runner killed the test at its own 30-minute
    // limit with no timeout error in the log.
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo partial; sleep 30 & wait"]);
    let started = std::time::Instant::now();
    let error = run_bounded_with_timeout(&mut cmd, Duration::from_millis(200))
        .expect_err("the child outlives the bound");
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(
        elapsed < Duration::from_secs(20),
        "the bound must bound the whole call, not just the wait on the direct child: {elapsed:?}"
    );
    let message = error.to_string();
    assert!(
        message.contains("partial"),
        "output written before the kill must still be attached: {message}"
    );
}

#[cfg(unix)]
#[test]
fn run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant() {
    // The success path has the same hazard as the timeout path, and no kill
    // ends it. The direct child exits 0 while the `sleep` it started keeps the
    // inherited stdout and stderr write ends open, so a drain that waited for
    // EOF would block for the grandchild's full lifetime *after* a successful
    // build. `collect_until` caps that collection at `DRAIN_GRACE` measured
    // from the exit, which is what this asserts: a 30 s grandchild must not
    // become a 30 s call.
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo finished; echo err >&2; sleep 30 &"]);
    let started = std::time::Instant::now();
    let output = run_bounded_with_timeout(&mut cmd, Duration::from_secs(10))
        .expect("a successful child must not be reported as a timeout");
    let elapsed = started.elapsed();
    assert!(
        output.status.success(),
        "the direct child's status must survive: {:?}",
        output.status
    );
    // Both pipes are drained by the same collection, so "the child's output
    // survived" is one claim about it rather than two: a drain that gave up on
    // either stream at the exit would lose that stream's text. The message
    // prints both so a failure still says which one went missing.
    let captured = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        captured.contains("finished") && captured.contains("err"),
        "output written before the exit must be captured: {captured:?}"
    );
    assert!(
        elapsed < Duration::from_secs(20),
        "the call must return after the grace period, not when the descendant finally exits: \
         {elapsed:?}"
    );
}

#[cfg(unix)]
#[test]
fn run_bounded_surfaces_spawn_failures() {
    let mut cmd = Command::new("definitely-not-a-real-binary-3f8a");
    let error = run_bounded_with_timeout(&mut cmd, Duration::from_secs(1))
        .expect_err("the child cannot spawn");
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[path = "nested_cargo_env/offline_setting.rs"]
mod offline_setting;
