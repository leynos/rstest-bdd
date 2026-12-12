//! Windows proof that a timed-out nested command takes its descendants with it.
//!
//! The spawned-process tests in `nested_cargo_env.rs` are gated to Unix, so the
//! job-object leg that `process-wrap` adds on Windows has no descendant test
//! there. This target is empty everywhere else. It follows the libtest pattern
//! used by `crates/rstest-bdd/tests/trybuild_macros/scoped_child.rs`: the outer
//! test re-runs the current binary as a helper, identified by an environment
//! marker supplied through `Command::env`, so no shell has to be present.

#![cfg(windows)]

use std::{
    env,
    ffi::OsStr,
    io::{self, Write as _},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use rstest_bdd_harness::nested_cargo::run_bounded_with_timeout;

/// Names the role this copy of the test binary should take.
const ROLE_VARIABLE: &str = "RSTEST_BDD_TREE_KILL_ROLE";
/// The leader spawns a descendant and waits for it.
const LEADER_ROLE: &str = "leader";
/// The descendant sleeps until the tree kill ends it.
const DESCENDANT_ROLE: &str = "descendant";
/// Wall-clock bound for the nested command the test times out.
const KILL_BOUND: Duration = Duration::from_secs(20);
/// How long the killed processes may take to disappear.
const STOP_BOUND: Duration = Duration::from_secs(10);
/// Interval between liveness probes.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// How long the helper and its descendant would live if nothing killed them.
const HELPER_LIFETIME: Duration = Duration::from_secs(120);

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
    let leader =
        parse_pid(&message, "leader=").expect("the leader's pid must be captured before the kill");
    let descendant = parse_pid(&message, "descendant=")
        .expect("the descendant's pid must be captured before the kill");
    let survivors = wait_until_stopped(leader, descendant, STOP_BOUND)?;
    assert!(
        survivors.is_empty(),
        "the timed-out tree must stop both processes; still running: {survivors:?}\n{message}"
    );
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
    if role.as_os_str() == OsStr::new(DESCENDANT_ROLE) {
        thread::sleep(HELPER_LIFETIME);
        return Ok(());
    }
    write_line(&format!("leader={}", std::process::id()))?;
    let mut descendant = helper_command(DESCENDANT_ROLE)?.spawn()?;
    write_line(&format!("descendant={}", descendant.id()))?;
    let _status = descendant.wait()?;
    Ok(())
}

/// A command that runs the helper test in a fresh copy of this binary.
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
        .env("LLVM_PROFILE_FILE", fixture_profile_pattern());
    Ok(command)
}

/// A per-process coverage pattern outside the workspace.
///
/// `%p` keeps the leader and the descendant in distinct files; the parent's
/// pid keeps concurrent test runs apart.
fn fixture_profile_pattern() -> std::path::PathBuf {
    env::temp_dir().join(format!(
        "rstest-bdd-tree-kill-{}-%p.profraw",
        std::process::id()
    ))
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

/// The pid that follows `label` in captured child output.
fn parse_pid(message: &str, label: &str) -> Option<u32> {
    message
        .split(label)
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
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

/// Liveness probe for a process this test did not spawn.
///
/// `std` can wait only on a child it owns, and parsing `tasklist` output would
/// depend on the runner's locale. The two calls below are the smallest stable
/// Win32 surface that answers "has this process exited?" without spawning
/// anything; the owned handle closes on every path.
#[expect(
    unsafe_code,
    reason = "Win32 process liveness has no safe wrapper in this tree; the calls are confined to this probe"
)]
mod probe {
    use std::{
        ffi::c_void,
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };

    /// Grants only the right the probe uses: waiting for the process to exit.
    const SYNCHRONIZE: u32 = 0x0010_0000;
    /// `WaitForSingleObject` result for a handle that has signalled.
    const WAIT_OBJECT_0: u32 = 0;
    /// `WaitForSingleObject` result for an unsignalled handle and no timeout.
    const WAIT_TIMEOUT: u32 = 258;
    /// `OpenProcess` failure code for an id that names no process.
    const ERROR_INVALID_PARAMETER: i32 = 87;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        /// Open an existing process by id; null means it could not be opened.
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        /// Wait for a handle to signal, up to `milliseconds`.
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    }

    /// Whether `pid` no longer names a running process.
    ///
    /// A process that has exited but whose object is still held open reports
    /// "stopped": it cannot run again, even if a handle outlives it briefly.
    pub(super) fn process_has_stopped(pid: u32) -> io::Result<bool> {
        // SAFETY: `OpenProcess` is called with a standard access right, no
        // handle inheritance, and a pid obtained from `Child::id`; it touches
        // no caller memory.
        let raw = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
        if raw.is_null() {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                // A pid that names no process cannot be opened. Any other
                // failure is the probe's, not evidence about the process.
                Some(ERROR_INVALID_PARAMETER) => Ok(true),
                _ => Err(error),
            };
        }
        // SAFETY: `raw` is a process handle opened above and not used
        // elsewhere; `OwnedHandle` closes it exactly once.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        // SAFETY: `handle` owns a valid handle for the duration of the call.
        let waited = unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) };
        match waited {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
}
