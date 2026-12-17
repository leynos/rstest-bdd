//! Windows proofs for the nested-Cargo process-tree kill.
//!
//! The spawned-process tests in `nested_cargo_env.rs` are gated to Unix, so the
//! job-object leg that `process-wrap` adds on Windows has no tests there. Two
//! behaviours need a Windows proof: a timed-out command takes its descendant
//! with it, and a successful command returns without waiting for a descendant
//! that keeps the inherited pipes open. The second matters because
//! `process-wrap` 10 reports a job-object child as running until the whole job
//! empties. This target is empty everywhere else. It follows the libtest
//! pattern used by `crates/rstest-bdd/tests/trybuild_macros/scoped_child.rs`:
//! the outer test re-runs the current binary as a helper, identified by an
//! environment marker supplied through `Command::env`, so no shell has to be
//! present.

#![cfg(windows)]

use std::{
    env,
    ffi::OsStr,
    io::{self, Write as _},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use camino::Utf8PathBuf;
use rstest_bdd_harness::nested_cargo::run_bounded_with_timeout;

/// Names the role this copy of the test binary should take.
const ROLE_VARIABLE: &str = "RSTEST_BDD_TREE_KILL_ROLE";
/// Marks a descendant that a successful leader leaves behind.
const DRAINED_VARIABLE: &str = "RSTEST_BDD_TREE_KILL_DRAINED";
/// The leader spawns a descendant and waits for it.
const LEADER_ROLE: &str = "leader";
/// The leader spawns a descendant and exits without waiting for it.
const SUCCESS_LEADER_ROLE: &str = "success-leader";
/// The descendant sleeps until the test's own cleanup ends it.
const DESCENDANT_ROLE: &str = "descendant";
/// Wall-clock bound for the nested command the test times out.
const KILL_BOUND: Duration = Duration::from_secs(20);
/// How long the killed processes may take to disappear.
const STOP_BOUND: Duration = Duration::from_secs(10);
/// Interval between liveness probes.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// Upper bound on how long a successful leader's call may take to return.
///
/// The runner drains a successful child's output until EOF or `DRAIN_GRACE`
/// after the exit, applying that grace to stdout and stderr separately, so a
/// lingering descendant can delay the call by up to two grace periods (about
/// four seconds) plus process-startup and scheduling margin. The 10 s ceiling
/// keeps the test honest about that bound instead of accepting any return
/// below the 30 s descendant lifetime: a mutant that raised the grace into the
/// tens of seconds would fail here. It is deliberately far below
/// [`DRAINED_DESCENDANT_LIFETIME`] and the killed-child [`KILL_BOUND`], either
/// of which a hang would approach.
const DRAIN_RETURN_BOUND: Duration = Duration::from_secs(10);
/// How long the helper and its descendant would live if nothing killed them.
const HELPER_LIFETIME: Duration = Duration::from_secs(120);
/// How long a successful leader's descendant is left running before cleanup.
///
/// Nothing kills this descendant: the bounded call returns while it lives, and
/// the success-path test ends it itself. The value only has to outlast the
/// drain grace period the call is allowed to spend.
const DRAINED_DESCENDANT_LIFETIME: Duration = Duration::from_secs(30);

/// Qualified name of the helper test, for libtest's `--exact` filter.
const HELPER_TEST_QUALIFIED: &str = concat!(module_path!(), "::descendant_helper");

/// A timed-out leader's descendant is terminated with it.
///
/// The leader prints both process ids before it waits, so the ids survive in
/// the timeout error's captured output even though the kill ends both
/// processes. The probe is validated against this running test process first:
/// a probe that reported everything as stopped would otherwise pass without
/// proving anything.
#[test]
fn run_bounded_kills_the_descendants_of_a_timed_out_child() -> io::Result<()> {
    assert!(
        !probe::process_has_stopped(std::process::id())?,
        "the probe must report this running test process as alive"
    );
    let mut helper = helper_command(LEADER_ROLE)?;
    let error = run_bounded_with_timeout(&mut helper, KILL_BOUND)
        .expect_err("the leader waits on its descendant and must outlive the bound");
    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the wall-clock bound, not a spawn failure, must end the call: {error}"
    );
    let message = error.to_string();
    // Both pids must be read before the wait, but a missing pid must not panic
    // and strand the processes the parse did find. When the leader parsed but
    // the descendant did not, stop the leader before returning, so it does not
    // outlive the test for `HELPER_LIFETIME`.
    let Some(leader) = parse_pid(&message, PidMarker::Leader) else {
        return Err(io::Error::other(format!(
            "the leader's pid was not captured before the kill; nothing to stop: {message}"
        )));
    };
    let Some(descendant) = parse_pid(&message, PidMarker::Descendant) else {
        let _ = stop_process(leader);
        return Err(io::Error::other(format!(
            "the descendant's pid was not captured before the kill; the leader was stopped: {message}"
        )));
    };
    let survivors = wait_until_stopped(leader, descendant, STOP_BOUND)?;
    // Capture the survivors before any cleanup: a cleanup step that killed a
    // straggler would otherwise hide the very regression this test exists to
    // catch. The result is asserted first, then the run is tidied.
    let stopped = survivors.is_empty();
    if !stopped {
        let _ = stop_process(descendant);
    }
    assert!(
        stopped,
        "the timed-out tree must stop both processes; still running: {survivors:?}\n{message}"
    );
    Ok(())
}

/// A successful leader with a lingering descendant still returns promptly.
///
/// `process-wrap` 10 reports a Windows job-object child as running until the
/// whole job empties. If the bounded wait used that rule, this leader's exit
/// would wait for its 30 s descendant and the call would be reported as a
/// timeout. Completion must instead be the leader's own exit, bounded only by
/// the drain grace period, so the assertions are: `Ok`, a success status, the
/// output written before the exit, and an elapsed time within
/// [`DRAIN_RETURN_BOUND`], well below the descendant's lifetime.
#[test]
fn run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant() -> io::Result<()>
{
    let mut helper = helper_command(SUCCESS_LEADER_ROLE)?;
    let started = Instant::now();
    let output = run_bounded_with_timeout(&mut helper, KILL_BOUND).map_err(|error| {
        io::Error::other(format!(
            "a successful leader must not be reported as a timeout: {error}"
        ))
    })?;
    let elapsed = started.elapsed();
    // Keep the streams separate: a collector that dropped one stream's text
    // would still pass a merged-buffer assertion, so each is checked against
    // its own field.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // Without the pid the test cannot stop the 30 s descendant it deliberately
    // leaves behind, so report the parse failure instead of panicking. There is
    // no other tracked process to clean up on this success path.
    let Some(descendant) = parse_pid(&stdout, PidMarker::Descendant) else {
        // `concat!` cannot use implicit capture, so `stdout` and `stderr` are
        // passed explicitly.
        return Err(io::Error::other(format!(
            concat!(
                "the helper's descendant pid was not captured on stdout before the exit; ",
                "its own lifetime ends it: stdout:\n{}\nstderr:\n{}"
            ),
            stdout, stderr
        )));
    };
    let descendant_still_running = !probe::process_has_stopped(descendant)?;
    // Stop the descendant before asserting, so a failing assertion below still
    // leaves no 30 s process behind on the runner.
    let cleaned = stop_process(descendant);
    assert!(
        output.status.success(),
        "the leader's success status must survive the lingering descendant: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        stdout,
        stderr
    );
    assert!(
        stdout.contains("finished-stdout"),
        "stdout written before the exit must be captured: {stdout:?}"
    );
    assert!(
        stderr.contains("finished-stderr"),
        "stderr written before the exit must be captured: {stderr:?}"
    );
    assert!(
        elapsed < DRAIN_RETURN_BOUND,
        "the call must return after the drain grace period, not when the descendant exits: {elapsed:?}"
    );
    // `concat!` is not a single literal, so it does not support implicit
    // format-argument capture; `cleaned` is passed explicitly. It is borrowed
    // here and consumed by `cleaned?` below, so both uses are valid.
    assert!(
        descendant_still_running,
        concat!(
            "the descendant must outlive the leader for this test to prove anything; ",
            "it had already stopped. Cleanup result: {:?}"
        ),
        &cleaned
    );
    cleaned?;
    Ok(())
}

/// The helper body: run it only in the child copy that carries a role marker.
///
/// In an ordinary suite run the marker is absent and this test passes without
/// doing anything, which is what lets the same binary serve both roles.
#[test]
fn descendant_helper() -> io::Result<()> {
    let Some(role) = env::var_os(ROLE_VARIABLE) else {
        return Ok(());
    };
    let role = role.as_os_str();
    if role == OsStr::new(DESCENDANT_ROLE) {
        let lifetime = if env::var_os(DRAINED_VARIABLE).is_some() {
            DRAINED_DESCENDANT_LIFETIME
        } else {
            HELPER_LIFETIME
        };
        thread::sleep(lifetime);
        return Ok(());
    }
    write_line(&format!("leader={}", std::process::id()))?;
    let mut descendant = helper_command(DESCENDANT_ROLE)?.spawn()?;
    write_line(&format!("descendant={}", descendant.id()))?;
    if role == OsStr::new(SUCCESS_LEADER_ROLE) {
        // Exit without waiting: the descendant keeps the inherited pipes open.
        // A distinct marker per stream lets the test prove each pipe was
        // captured independently rather than through one merged buffer.
        drop(descendant);
        write_line("finished-stdout")?;
        write_err_line("finished-stderr")?;
        return Ok(());
    }
    let _status = descendant.wait()?;
    Ok(())
}

/// Write one line to standard error and flush it before the next step.
fn write_err_line(line: &str) -> io::Result<()> {
    let mut stderr = io::stderr();
    writeln!(stderr, "{line}")?;
    stderr.flush()
}

/// Run the helper test in a fresh copy of this binary, as `role`.
///
/// The coverage pattern is redirected here, and only here: this child is a
/// fixture, so its profile is not the run's measurement, and without a pattern
/// an instrumented copy would drop a default `.profraw` beside the crate.
fn helper_command(role: &str) -> io::Result<Command> {
    let mut command = Command::new(env::current_exe()?);
    command
        .args([
            "--exact",
            libtest_name(HELPER_TEST_QUALIFIED),
            "--nocapture",
        ])
        .env(ROLE_VARIABLE, role)
        .env("LLVM_PROFILE_FILE", fixture_profile_pattern()?);
    if role == SUCCESS_LEADER_ROLE {
        // The descendant the leader leaves behind lives briefly, so a failed
        // success-path assertion cannot strand a long process on the runner.
        command.env(DRAINED_VARIABLE, "1");
    }
    Ok(command)
}

/// A per-process coverage pattern outside the workspace.
///
/// `%p` keeps the leader and the descendant in distinct files; the parent's
/// pid keeps concurrent test runs apart. It is a [`Utf8PathBuf`] so a
/// non-UTF-8 temporary directory (possible on some hosts) surfaces as an error
/// through `helper_command` rather than being lossily mangled.
fn fixture_profile_pattern() -> io::Result<Utf8PathBuf> {
    let name = format!("rstest-bdd-tree-kill-{}-%p.profraw", std::process::id());
    let base = Utf8PathBuf::try_from(env::temp_dir()).map_err(|error| {
        io::Error::other(format!(
            "the temporary directory is not valid UTF-8 for the coverage pattern: {error}"
        ))
    })?;
    Ok(base.join(name))
}

/// The name libtest filters on: the binary's crate segment is not part of it.
fn libtest_name(qualified: &str) -> &str {
    qualified
        .split_once("::")
        .map_or(qualified, |(_crate, rest)| rest)
}

/// Write one line to standard output and flush it before the next step.
fn write_line(line: &str) -> io::Result<()> {
    let mut stdout = io::stdout();
    writeln!(stdout, "{line}")?;
    stdout.flush()
}

/// The pid the helper prints, keyed by which process it names.
///
/// A small enum keeps the marker a closed set rather than an arbitrary
/// `&str`, so a typo cannot silently match nothing and `parse_pid` takes one
/// string rather than two.
#[derive(Debug, Clone, Copy)]
enum PidMarker {
    Leader,
    Descendant,
}

impl PidMarker {
    /// The exact `key=value` prefix the helper writes for this process.
    fn label(self) -> &'static str {
        match self {
            Self::Leader => "leader=",
            Self::Descendant => "descendant=",
        }
    }
}

/// The pid that follows `marker` in captured child output.
fn parse_pid(message: &str, marker: PidMarker) -> Option<u32> {
    message
        .split(marker.label())
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// End the test's own lingering descendant, then wait briefly for it to go.
///
/// The bounded runner never reaches a descendant that outlived a successful
/// leader, so the success-path test must clean up its own fixture.
fn stop_process(pid: u32) -> io::Result<()> {
    probe::terminate_process(pid)?;
    let deadline = Instant::now() + STOP_BOUND;
    while !probe::process_has_stopped(pid)? && Instant::now() < deadline {
        thread::sleep(POLL_INTERVAL);
    }
    if probe::process_has_stopped(pid)? {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the test's descendant {pid} was still running after {STOP_BOUND:?}"
        )))
    }
}

/// Poll both processes under one deadline, returning the ids still running.
fn wait_until_stopped(leader: u32, descendant: u32, budget: Duration) -> io::Result<Vec<u32>> {
    let deadline = Instant::now() + budget;
    loop {
        let mut survivors = Vec::new();
        for pid in [leader, descendant] {
            if !probe::process_has_stopped(pid)? {
                survivors.push(pid);
            }
        }
        if survivors.is_empty() || Instant::now() >= deadline {
            return Ok(survivors);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Liveness probe and cleanup for processes this test did not spawn.
///
/// `std` can wait only on a child it owns, and parsing `tasklist` output would
/// depend on the runner's locale. The probe lives in `probe.rs` so this file
/// stays under the repository's 400-line source limit; every handle it opens is
/// owned and closed on each path, and its `unsafe` is confined to that file.
#[expect(
    unsafe_code,
    reason = "Win32 process liveness has no safe wrapper in this tree; the calls are confined to the probe module"
)]
#[path = "nested_cargo_tree_kill_windows/probe.rs"]
mod probe;
