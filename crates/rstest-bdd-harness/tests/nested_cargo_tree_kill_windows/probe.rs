//! Win32 process liveness and termination for the tree-kill tests.
//!
//! The tests must observe whether a process this test binary did not spawn has
//! exited, and end the one lingering descendant a successful leader leaves
//! behind. `std` offers neither for a process it does not own, and shelling out
//! to `tasklist` would depend on the runner's locale, so this module wraps the
//! two `kernel32` calls it needs and owns every handle it opens. The `unsafe`
//! in here is deliberately confined to this module.
//!
//! PID reuse: `process_has_stopped` answers "has this pid exited?" and a pid
//! the OS has since reissued to a new process reads as running. That can only
//! produce a false failure (a stopped process mistaken for a live one), never a
//! false pass, so a flaky failure here is more likely a reused pid than a
//! regression in the tree kill.

use std::{
    ffi::c_void,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};

/// Grants only the right the probe uses: waiting for the process to exit.
const SYNCHRONIZE: u32 = 0x0010_0000;
/// The right `TerminateProcess` requires, for the test's own cleanup.
const TERMINATE: u32 = 0x0001;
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
    /// End a process and every process it created.
    fn TerminateProcess(handle: *mut c_void, exit_code: u32) -> i32;
}

/// Whether `pid` no longer names a running process.
///
/// A process that has exited but whose object is still held open reports
/// "stopped": it cannot run again, even if a handle outlives it briefly.
pub(super) fn process_has_stopped(pid: u32) -> io::Result<bool> {
    // SAFETY: `OpenProcess` is called with a standard access right, no handle
    // inheritance, and a pid obtained from `Child::id`; it touches no caller
    // memory.
    let raw = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if raw.is_null() {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            // A pid that names no process cannot be opened. Any other failure
            // is the probe's, not evidence about the process.
            Some(ERROR_INVALID_PARAMETER) => Ok(true),
            _ => Err(error),
        };
    }
    // SAFETY: `raw` is a process handle opened above and not used elsewhere;
    // `OwnedHandle` closes it exactly once.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    // SAFETY: `handle` owns a valid handle for the duration of the call.
    let waited = unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) };
    match waited {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(io::Error::last_os_error()),
    }
}

/// End `pid` and everything it started, treating an already-gone process as
/// success.
///
/// Used only to clean up the test's own lingering descendant; the bounded
/// runner's own kill path is what the timeout test exercises.
pub(super) fn terminate_process(pid: u32) -> io::Result<()> {
    // SAFETY: `OpenProcess` is called as in `process_has_stopped`, with the one
    // additional right `TerminateProcess` requires.
    let raw = unsafe { OpenProcess(SYNCHRONIZE | TERMINATE, 0, pid) };
    if raw.is_null() {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(ERROR_INVALID_PARAMETER) => Ok(()),
            _ => Err(error),
        };
    }
    // SAFETY: `raw` is a process handle opened above and not used elsewhere;
    // `OwnedHandle` closes it exactly once.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    // SAFETY: `handle` owns a valid process handle with terminate access.
    let ended = unsafe { TerminateProcess(handle.as_raw_handle(), 1) };
    if ended == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
