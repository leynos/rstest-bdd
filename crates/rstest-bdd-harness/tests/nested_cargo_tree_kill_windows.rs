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
//!
//! Each helper publishes its pid and Win32 creation stamp to a readiness file,
//! which the outer test observes while the bounded call is still running. The
//! test opens owned handles, verifies each creation stamp against the published
//! one so a reused pid cannot be armed, and confirms both fixture processes are
//! alive, so a fixture that never started cannot pass the kill assertion. Both
//! the bounded call and the observer run on worker threads behind an
//! independent outer bound, so a hung runner under test fails the test itself.

#![cfg(windows)]

use std::{
    env,
    ffi::OsStr,
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use camino::Utf8PathBuf;

use crate::probe::ProcessHandle;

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
/// Marker the leader prints once the descendant has published its pid.
const DESCENDANT_READY_MARKER: &str = "descendant-ready";
/// Wall-clock bound for the nested command the test times out.
const KILL_BOUND: Duration = Duration::from_secs(20);
/// How long the killed processes may take to disappear.
const STOP_BOUND: Duration = Duration::from_secs(10);
/// How long the fixture may take to publish its readiness files.
const READY_BOUND: Duration = Duration::from_secs(10);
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
/// Independent outer bound for a bounded call in either test.
///
/// The timeout call should return within about [`KILL_BOUND`] plus two drain
/// grace periods (about 24 s), and the success call within
/// [`DRAIN_RETURN_BOUND`]. This bound makes the test fail on its own budget if
/// the runner under test hangs, rather than depending on the test runner's own
/// watchdog. It stays below [`HELPER_LIFETIME`], so a call that waited for the
/// helper's sleep instead of the bound is reported by the test.
const CALL_OUTER_BOUND: Duration = Duration::from_secs(35);
/// Extra time allowed for the observer to arm handles and check liveness.
const OBSERVE_MARGIN: Duration = Duration::from_secs(20);
/// Finite fail-safe lifetime of a killed fixture helper and its descendant.
///
/// This is the issue coding plan's fixture lifetime. It sits above
/// [`KILL_BOUND`] so a healthy timeout kill, not the sleep, ends the fixture;
/// if a failed kill or a dropped fixture stranded either helper, the sleep
/// would end it after this lifetime rather than leaving it running.
const HELPER_LIFETIME: Duration = Duration::from_secs(45);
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
/// The outer test observes both fixture processes through readiness files while
/// the bounded call runs: it opens owned handles whose creation stamps match the
/// published identities, arms them only after that check, and confirms both are
/// running before the timeout. Only then does it accept the timeout, and only
/// then does it require both retained handles to signal within [`STOP_BOUND`].
/// The probe is validated against this running test process first.
#[test]
fn run_bounded_kills_the_descendants_of_a_timed_out_child() -> io::Result<()> {
    let probe_check = ProcessHandle::open_unarmed(std::process::id())?;
    assert!(
        probe_check.is_running()?,
        "the probe must report this running test process as alive"
    );
    let ready = fixture::ReadyDir::create("kill")?;
    let leader_file = ready.leader_file();
    let descendant_file = ready.descendant_file();
    let helper = helper_command(LEADER_ROLE, ready.path())?;
    let started = Instant::now();
    let observer = call::spawn_observer(move || {
        fixture::observe_timeout(&leader_file, &descendant_file, READY_BOUND, started)
    });
    let call_handle = call::spawn_bounded_call(helper, KILL_BOUND);
    let observed = observer.wait(READY_BOUND + OBSERVE_MARGIN, "the readiness observation")??;
    let remaining = CALL_OUTER_BOUND.saturating_sub(started.elapsed());
    let error = call_handle
        .wait(remaining, "run_bounded_with_timeout")?
        .expect_err("the leader waits on its descendant and must outlive the bound");
    let message = error.to_string();
    // Establish the precondition before trusting the kill result: both fixture
    // processes were alive before the bound expired. A fixture that exited
    // early would otherwise make the "both stopped" assertion vacuous.
    // The live observation runs inside the bounded call, so these two checks
    // hold while the call is still running: the handles are unsignalled and
    // their check happened before the bound expired.
    assert!(
        observed.both_alive && observed.checked_after < KILL_BOUND,
        "both fixture processes must be alive before the timeout; alive={} after={:?}\n{message}",
        observed.both_alive,
        observed.checked_after
    );
    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the wall-clock bound, not a spawn failure, must end the call: {error}"
    );
    assert!(
        message.contains(DESCENDANT_READY_MARKER),
        "the captured output must carry the leader's readiness marker: {message}"
    );
    let deadline = Instant::now() + STOP_BOUND;
    let leader_stopped = observed.leader.wait_until_stopped(deadline)?;
    let descendant_stopped = observed.descendant.wait_until_stopped(deadline)?;
    // Record the survivors before cleanup: dropping the armed handles below
    // would otherwise hide the very regression this test exists to catch.
    let mut survivors = Vec::new();
    if !leader_stopped {
        survivors.push(observed.leader.pid());
    }
    if !descendant_stopped {
        survivors.push(observed.descendant.pid());
    }
    assert!(
        survivors.is_empty(),
        "the timed-out tree must stop both processes; still running: {survivors:?}\n{message}"
    );
    Ok(())
}

/// A successful leader with a lingering descendant still returns promptly.
///
/// `process-wrap` 10 reports a Windows job-object child as running until the
/// whole job empties. If the bounded wait used that rule, this leader's exit
/// would wait for its 30 s descendant and be reported as a timeout. Completion
/// is the leader's own exit, bounded only by the drain grace period: the test
/// requires `Ok`, a success status, the output written before the exit, a
/// descendant still alive at return, and an elapsed time within
/// [`DRAIN_RETURN_BOUND`].
#[test]
fn run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant() -> io::Result<()>
{
    let ready = fixture::ReadyDir::create("success")?;
    let descendant_file = ready.descendant_file();
    let helper = helper_command(SUCCESS_LEADER_ROLE, ready.path())?;
    let started = Instant::now();
    let observer = call::spawn_observer(move || {
        fixture::observe_success(&descendant_file, READY_BOUND, started)
    });
    let call_handle = call::spawn_bounded_call(helper, KILL_BOUND);
    let observed = observer.wait(READY_BOUND + OBSERVE_MARGIN, "the readiness observation")??;
    let remaining = CALL_OUTER_BOUND.saturating_sub(started.elapsed());
    let output = call_handle
        .wait(remaining, "run_bounded_with_timeout")?
        .map_err(|error| {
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
    let descendant_still_running = observed.descendant.is_running()?;
    // Stop the descendant before asserting, so a failing assertion below still
    // leaves no 30 s process behind on the runner. The retained handle is
    // armed for Drop cleanup as well.
    let cleaned = stop_process(&observed.descendant);
    assert!(
        observed.alive,
        "the descendant must be alive when its handle is opened; checked after {:?}",
        observed.checked_after
    );
    assert!(
        descendant_still_running,
        concat!(
            "the descendant must outlive the leader for this test to prove anything; ",
            "it had already stopped. Cleanup result: {:?}"
        ),
        &cleaned
    );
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
    cleaned?;
    Ok(())
}

/// The helper body: runs only in the child copy that carries a role marker.
///
/// Ignored in an ordinary suite run; the outer tests re-execute with
/// `--ignored` and the role marker.
#[test]
#[ignore = "fixture entry; the outer tests re-execute this binary with --ignored"]
fn descendant_helper() -> io::Result<()> {
    let Some(role) = env::var_os(ROLE_VARIABLE) else {
        return Ok(());
    };
    let role = role.as_os_str();
    let ready = env::var_os(fixture::READY_DIR_VARIABLE)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("the fixture role has no readiness directory"))?;
    let own_identity = fixture::Identity {
        pid: std::process::id(),
        created: probe::current_creation_time()?,
    };
    if role == OsStr::new(DESCENDANT_ROLE) {
        let lifetime = if env::var_os(DRAINED_VARIABLE).is_some() {
            DRAINED_DESCENDANT_LIFETIME
        } else {
            HELPER_LIFETIME
        };
        fixture::publish_identity(&ready, fixture::DESCENDANT_FILE, own_identity)?;
        thread::sleep(lifetime);
        return Ok(());
    }
    fixture::publish_identity(&ready, fixture::LEADER_FILE, own_identity)?;
    let mut descendant = helper_command(DESCENDANT_ROLE, &ready)?.spawn()?;
    // Wait for the descendant's identity before saying the fixture is ready,
    // so the observer can open and verify both handles while both live.
    fixture::wait_for_identity(
        &ready.join(fixture::DESCENDANT_FILE),
        "descendant",
        READY_BOUND,
    )?;
    write_line(DESCENDANT_READY_MARKER)?;
    if role == OsStr::new(SUCCESS_LEADER_ROLE) {
        // Exit without waiting: the descendant keeps the inherited pipes open.
        // A distinct marker per stream proves each pipe was captured
        // independently rather than through one merged buffer.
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
fn helper_command(role: &str, ready_dir: &Path) -> io::Result<Command> {
    let mut command = Command::new(env::current_exe()?);
    command
        .args([
            "--exact",
            libtest_name(HELPER_TEST_QUALIFIED),
            "--ignored",
            "--nocapture",
        ])
        .env(ROLE_VARIABLE, role)
        .env(fixture::READY_DIR_VARIABLE, ready_dir)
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

/// End the test's own lingering descendant, then wait briefly for it to go.
///
/// The bounded runner never reaches a descendant that outlived a successful
/// leader, so the success-path test must clean up its own fixture through the
/// retained handle it opened while the descendant was alive.
fn stop_process(descendant: &ProcessHandle) -> io::Result<()> {
    if let Err(error) = descendant.terminate() {
        // A process that exited on its own cannot be terminated; accept the
        // error only once the handle shows it has stopped.
        if descendant.is_running()? {
            return Err(error);
        }
    }
    if descendant.wait_until_stopped(Instant::now() + STOP_BOUND)? {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the test's descendant {} was still running after {STOP_BOUND:?}",
            descendant.pid()
        )))
    }
}

/// Independent outer bounds for the tree-kill tests.
///
/// The worker-thread helpers live in their own child module so this file stays
/// under the repository's 400-line source limit.
#[path = "nested_cargo_tree_kill_windows/call.rs"]
mod call;
/// Readiness files and pre-timeout observation for the tree-kill fixtures.
///
/// The fixture protocol lives in its own child module so this file stays under
/// the repository's 400-line source limit.
#[path = "nested_cargo_tree_kill_windows/fixture.rs"]
mod fixture;
/// Owned Win32 process handles for the tree-kill tests.
///
/// The probe lives in its own child module so this file stays under the
/// repository's 400-line source limit, and its `unsafe` is confined there.
#[expect(
    unsafe_code,
    reason = "Win32 process handles have no safe wrapper in this tree; the calls are confined to the probe module"
)]
#[path = "nested_cargo_tree_kill_windows/probe.rs"]
mod probe;
