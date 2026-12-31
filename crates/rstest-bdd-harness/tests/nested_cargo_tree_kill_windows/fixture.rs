//! Readiness files and pre-timeout observation for the Windows tree-kill
//! fixtures.
//!
//! The outer tests cannot reach the `std::process::Child` that
//! `run_bounded_with_timeout` spawns, so each fixture process publishes its pid
//! and its Win32 creation stamp to a file that appears atomically. An observer
//! thread runs alongside the bounded call: it learns both identities while the
//! call is still running, opens owned handles before the timeout, verifies
//! each handle's creation stamp matches the published one (rejecting a pid
//! Windows has reused), and confirms both processes are alive. That is what
//! makes the timeout assertion non-vacuous — the test has already established
//! a live leader and descendant before the bound expires — and it keeps an
//! armed cleanup handle from naming an unrelated process.
//!
//! A fresh directory is created exclusively per outer test, so concurrent
//! tests stay apart and a stale directory from an abnormal previous run whose
//! pid was reused is never adopted; its guard removes it on every exit path.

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
    /// Create a fresh, exclusively owned readiness directory for `label`.
    ///
    /// `create_dir` fails with `AlreadyExists` rather than reusing a directory
    /// left by an abnormal previous run whose test pid was reused; the caller
    /// retries with the next serial when that happens.
    pub(super) fn create(label: &str) -> io::Result<Self> {
        loop {
            let serial = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "rstest-bdd-tree-kill-{}-{label}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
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

/// A fixture process's published identity: its pid and creation stamp.
#[derive(Debug, Clone, Copy)]
pub(super) struct Identity {
    /// The published pid.
    pub(super) pid: u32,
    /// The process's Win32 creation time, in 100 ns ticks.
    pub(super) created: u64,
}

/// Publish `identity` as `dir`/`name` atomically: write a temporary file in the
/// same directory, then rename it into place so a reader never sees a partial
/// line.
pub(super) fn publish_identity(dir: &Path, name: &str, identity: Identity) -> io::Result<()> {
    let temporary = dir.join(format!("{name}.tmp-{}", identity.pid));
    fs::write(
        &temporary,
        format!("{} {}\n", identity.pid, identity.created),
    )?;
    fs::rename(&temporary, dir.join(name))
}

/// Read a published identity, returning `None` while its file does not exist.
pub(super) fn read_identity(path: &Path) -> io::Result<Option<Identity>> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let parsed = text.split_whitespace().collect::<Vec<_>>();
            let [pid, created] = parsed.as_slice() else {
                return Err(io::Error::other(format!(
                    "readiness file {} does not hold a pid and creation stamp",
                    path.display()
                )));
            };
            let pid = pid.parse::<u32>().map_err(|error| {
                io::Error::other(format!(
                    "readiness file {} has an invalid pid: {error}",
                    path.display()
                ))
            })?;
            let created = created.parse::<u64>().map_err(|error| {
                io::Error::other(format!(
                    "readiness file {} has an invalid creation stamp: {error}",
                    path.display()
                ))
            })?;
            Ok(Some(Identity { pid, created }))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Wait for one readiness file to publish an identity within `budget`.
pub(super) fn wait_for_identity(path: &Path, what: &str, budget: Duration) -> io::Result<Identity> {
    let deadline = Instant::now() + budget;
    loop {
        if let Some(identity) = read_identity(path)? {
            return Ok(identity);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(format!(
                "the {what} did not publish its identity at {} within {budget:?}",
                path.display()
            )));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Wait for both fixture roles to publish their identities within `budget`.
fn wait_for_both(
    leader_file: &Path,
    descendant_file: &Path,
    budget: Duration,
) -> io::Result<(Identity, Identity)> {
    let deadline = Instant::now() + budget;
    loop {
        let leader = read_identity(leader_file)?;
        let descendant = read_identity(descendant_file)?;
        if let (Some(leader), Some(descendant)) = (leader, descendant) {
            return Ok((leader, descendant));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(format!(
                "the fixture did not publish both identities within {budget:?}"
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
    let (leader_id, descendant_id) = wait_for_both(leader_file, descendant_file, budget)?;
    let leader = ProcessHandle::open_verified(leader_id.pid, leader_id.created)?;
    let descendant = ProcessHandle::open_verified(descendant_id.pid, descendant_id.created)?;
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
    let descendant_id = wait_for_identity(descendant_file, "descendant", budget)?;
    let descendant = ProcessHandle::open_verified(descendant_id.pid, descendant_id.created)?;
    let alive = descendant.is_running()?;
    Ok(ObservedSuccess {
        descendant,
        alive,
        checked_after: started.elapsed(),
    })
}
