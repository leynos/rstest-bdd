//! Readiness files and pre-timeout observation for the Windows tree-kill
//! fixtures.
//!
//! The outer tests cannot reach the `std::process::Child` that
//! `run_bounded_with_timeout` spawns, so each fixture process publishes its pid
//! to a file that appears atomically. An observer thread runs alongside the
//! bounded call: it learns both pids while the call is still running, opens
//! owned handles before the timeout and confirms both processes are alive.
//! That is what makes the timeout assertion non-vacuous — the test has already
//! established a live leader and descendant before the bound expires.
//!
//! A unique directory per outer test keeps concurrent tests apart, and its
//! guard removes the directory on every exit path.

use std::{
    fs,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use super::probe::ProcessHandle;

/// Environment variable naming this run's readiness directory.
pub(super) const READY_DIR_VARIABLE: &str = "RSTEST_BDD_TREE_KILL_READY_DIR";
/// Readiness file the leader publishes its pid in.
pub(super) const LEADER_FILE: &str = "leader.pid";
/// Readiness file the descendant publishes its pid in.
pub(super) const DESCENDANT_FILE: &str = "descendant.pid";
/// Interval between readiness probes.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Distinguishes concurrent fixtures within one test process.
static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

/// A per-test readiness directory removed when the test returns.
pub(super) struct ReadyDir {
    /// The directory the fixture processes publish their pids in.
    path: PathBuf,
}

impl ReadyDir {
    /// Create a unique readiness directory for `label`.
    pub(super) fn create(label: &str) -> io::Result<Self> {
        let serial = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rstest-bdd-tree-kill-{}-{label}-{serial}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    /// The directory path, passed to children through the environment.
    #[must_use]
    pub(super) fn path(&self) -> &Path { &self.path }

    /// The leader's readiness file.
    #[must_use]
    pub(super) fn leader_file(&self) -> PathBuf { self.path.join(LEADER_FILE) }

    /// The descendant's readiness file.
    #[must_use]
    pub(super) fn descendant_file(&self) -> PathBuf { self.path.join(DESCENDANT_FILE) }
}

impl Drop for ReadyDir {
    /// Remove the readiness directory and any file left in it.
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.path); }
}

/// Publish `pid` as `dir`/`name` atomically: write a temporary file in the same
/// directory, then rename it into place so a reader never sees a partial pid.
pub(super) fn publish_pid(dir: &Path, name: &str, pid: u32) -> io::Result<()> {
    let temporary = dir.join(format!("{name}.tmp-{pid}"));
    fs::write(&temporary, format!("{pid}\n"))?;
    fs::rename(&temporary, dir.join(name))
}

/// Read a published pid, returning `None` while its file does not exist yet.
pub(super) fn read_pid(path: &Path) -> io::Result<Option<u32>> {
    match fs::read_to_string(path) {
        Ok(text) => text.trim().parse::<u32>().map(Some).map_err(|error| {
            io::Error::other(format!(
                "readiness file {} is not a pid: {error}",
                path.display()
            ))
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Wait for one readiness file to publish a pid within `budget`.
pub(super) fn wait_for_pid(path: &Path, what: &str, budget: Duration) -> io::Result<u32> {
    let deadline = Instant::now() + budget;
    loop {
        if let Some(pid) = read_pid(path)? {
            return Ok(pid);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(format!(
                "the {what} did not publish its pid at {} within {budget:?}",
                path.display()
            )));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Wait for both fixture roles to publish their pids within `budget`.
fn wait_for_both(
    leader_file: &Path,
    descendant_file: &Path,
    budget: Duration,
) -> io::Result<(u32, u32)> {
    let deadline = Instant::now() + budget;
    loop {
        let leader = read_pid(leader_file)?;
        let descendant = read_pid(descendant_file)?;
        if let (Some(leader), Some(descendant)) = (leader, descendant) {
            return Ok((leader, descendant));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(format!(
                "the fixture did not publish both pids within {budget:?}"
            )));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// What the timeout fixture looked like before the bound expired.
pub(super) struct ObservedTimeout {
    /// Armed handle for the leader, opened while it was alive.
    pub(super) leader: ProcessHandle,
    /// Armed handle for the descendant, opened while it was alive.
    pub(super) descendant: ProcessHandle,
    /// Both handles were unsignalled when checked.
    pub(super) both_alive: bool,
    /// How long after the bounded call started that check ran.
    pub(super) checked_after: Duration,
}

/// Observe the timeout fixture while `run_bounded_with_timeout` runs: wait for
/// both roles' readiness files, open armed handles, and record liveness.
pub(super) fn observe_timeout(
    leader_file: &Path,
    descendant_file: &Path,
    budget: Duration,
    started: Instant,
) -> io::Result<ObservedTimeout> {
    let (leader_pid, descendant_pid) = wait_for_both(leader_file, descendant_file, budget)?;
    let leader = ProcessHandle::open(leader_pid)?;
    let descendant = ProcessHandle::open(descendant_pid)?;
    let both_alive = leader.is_running()? && descendant.is_running()?;
    Ok(ObservedTimeout {
        leader,
        descendant,
        both_alive,
        checked_after: started.elapsed(),
    })
}

/// What the successful-leader fixture looked like as the call returned.
pub(super) struct ObservedSuccess {
    /// Armed handle for the lingering descendant.
    pub(super) descendant: ProcessHandle,
    /// The descendant was running when its handle was checked.
    pub(super) alive: bool,
    /// How long after the bounded call started that check ran.
    pub(super) checked_after: Duration,
}

/// Observe the success fixture while `run_bounded_with_timeout` runs: wait for
/// the descendant's readiness file, open its armed handle, and record liveness.
pub(super) fn observe_success(
    descendant_file: &Path,
    budget: Duration,
    started: Instant,
) -> io::Result<ObservedSuccess> {
    let descendant_pid = wait_for_pid(descendant_file, "descendant", budget)?;
    let descendant = ProcessHandle::open(descendant_pid)?;
    let alive = descendant.is_running()?;
    Ok(ObservedSuccess {
        descendant,
        alive,
        checked_after: started.elapsed(),
    })
}
