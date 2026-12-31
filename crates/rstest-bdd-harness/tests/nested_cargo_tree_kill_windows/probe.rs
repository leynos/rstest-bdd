//! Win32 process handles for the tree-kill tests.
//!
//! The tests must observe whether processes this test binary did not spawn
//! have exited, and end fixture processes that a failing assertion would
//! otherwise leave behind. `std` offers neither for a process it did not
//! create, and shelling out to `tasklist` would depend on the runner's locale,
//! so this module wraps the three `kernel32` calls it needs and owns every
//! handle it opens.
//!
//! Each handle is opened while its process is known to be alive and retained
//! for the rest of the test, so cleanup can never be diverted by the OS
//! reusing a pid: an exited process keeps its handle valid, and a later process
//! with the same pid is a different object. Opening the handle arms a cleanup
//! backstop; `Drop` terminates a still-running fixture if an assertion or probe
//! fails before the test's own cleanup runs.

use std::{
    ffi::c_void,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    thread,
    time::{Duration, Instant},
};

/// Grants only waiting rights plus termination for cleanup.
const SYNCHRONIZE: u32 = 0x0010_0000;
/// The right `TerminateProcess` requires.
const TERMINATE: u32 = 0x0001;
/// `WaitForSingleObject` result for a handle that has signalled.
const WAIT_OBJECT_0: u32 = 0;
/// `WaitForSingleObject` result for an unsignalled handle and no timeout.
const WAIT_TIMEOUT: u32 = 258;
/// Interval between liveness probes while waiting under a deadline.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

#[link(name = "kernel32")]
unsafe extern "system" {
    /// Open an existing process by id; null means it could not be opened.
    fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
    /// Wait for a handle to signal, up to `milliseconds`.
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    /// End a process and every process it created.
    fn TerminateProcess(handle: *mut c_void, exit_code: u32) -> i32;
}

/// An owned handle to a fixture process, opened while that process is known
/// alive so later liveness checks and cleanup cannot be diverted by PID reuse.
pub(super) struct ProcessHandle {
    /// The owned Win32 process handle; closing it never ends the process.
    handle: OwnedHandle,
    /// The pid this handle was opened for, kept for diagnostics.
    pid: u32,
    /// Whether `Drop` may terminate a still-running process.
    armed: bool,
}

impl ProcessHandle {
    /// Open `pid` and arm cleanup for it.
    pub(super) fn open(pid: u32) -> io::Result<Self> { Self::with_cleanup(pid, true) }

    /// Open `pid` for a probe of a process the test must never kill.
    pub(super) fn open_unarmed(pid: u32) -> io::Result<Self> { Self::with_cleanup(pid, false) }

    /// Open `pid` with the given cleanup arming.
    fn with_cleanup(pid: u32, armed: bool) -> io::Result<Self> {
        // SAFETY: `OpenProcess` is called with standard access rights, no
        // handle inheritance, and a pid the caller just read from a fixture's
        // readiness file or took from this test process; it touches no caller
        // memory.
        let raw = unsafe { OpenProcess(SYNCHRONIZE | TERMINATE, 0, pid) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a process handle opened above and not used
        // elsewhere; `OwnedHandle` closes it exactly once.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        Ok(Self { handle, pid, armed })
    }

    /// The pid this handle was opened for.
    pub(super) fn pid(&self) -> u32 { self.pid }

    /// Whether the process is still running (its handle is unsignalled).
    pub(super) fn is_running(&self) -> io::Result<bool> {
        // SAFETY: `self.handle` owns a valid handle for the duration of the
        // call.
        let waited = unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) };
        match waited {
            WAIT_OBJECT_0 => Ok(false),
            WAIT_TIMEOUT => Ok(true),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Poll until the process has stopped or `deadline` passes.
    ///
    /// Returns `true` when the handle signalled and `false` when the deadline
    /// passed first.
    pub(super) fn wait_until_stopped(&self, deadline: Instant) -> io::Result<bool> {
        loop {
            if !self.is_running()? {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            thread::sleep(POLL_INTERVAL);
        }
    }

    /// End this process.
    pub(super) fn terminate(&self) -> io::Result<()> {
        // SAFETY: `self.handle` owns a valid handle with terminate access for
        // the duration of the call.
        let ended = unsafe { TerminateProcess(self.handle.as_raw_handle(), 1) };
        if ended == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for ProcessHandle {
    /// Cleanup backstop armed by opening the handle: attempt to terminate a
    /// fixture that a failing assertion or probe would otherwise leave alive.
    fn drop(&mut self) {
        if self.armed && !matches!(self.is_running(), Ok(false)) {
            let _ = self.terminate();
        }
    }
}
