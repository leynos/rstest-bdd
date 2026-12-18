//! The operating system's normalized spelling of a resolved Windows path.
//!
//! Component arithmetic resolves links and collapses `.` and `..`, but it
//! cannot reproduce the two normalizations the volume owns: the on-disk case of
//! a name and the long form of an 8.3 short name. `std::fs::canonicalize`
//! reports both because it asks the handle; the preparation may not call it,
//! so this module asks the same API with the handle cap-std already holds.
//!
//! The path is opened through the capability that already holds its parent, so
//! the call adds no authority: it only asks the operating system to name a
//! handle the walk had already reached. The handle queries return `Option` and
//! the caller falls back to the component spelling, because a normalized name
//! is an improvement to the digest's fidelity, not a reason to refuse a
//! readable tree.

use std::{
    ffi::{OsStr, OsString},
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, RawHandle},
    },
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_NAME_NORMALIZED,
    GetFinalPathNameByHandleW,
    VOLUME_NAME_DOS,
};

use super::{open_dir, verbatim_spelling};

/// The identity of `resolved`, spelled the way the operating system spells it.
///
/// `parent` is the capability on `resolved`'s containing directory, which is
/// the handle the resolver already holds when it finishes. A filesystem root
/// has no final name, so the root is opened instead. When the normalized name
/// cannot be obtained, the caller's component spelling is used.
pub(super) fn normalized_spelling(parent: &Dir, resolved: &Path) -> PathBuf {
    let normalized = match resolved.file_name() {
        Some(name) => normalized_below(parent, name),
        None => open_dir(resolved)
            .ok()
            .and_then(|root| final_path(root.as_raw_handle())),
    };
    normalized.unwrap_or_else(|| verbatim_spelling(resolved.to_path_buf()))
}

/// Open `name` through `parent` and ask the operating system for its path.
fn normalized_below(parent: &Dir, name: &OsStr) -> Option<PathBuf> {
    if let Ok(directory) = parent.open_dir(name) {
        return final_path(directory.as_raw_handle());
    }
    let file = parent.open(name).ok()?;
    final_path(file.as_raw_handle())
}

/// Ask the operating system for the normalized final path of `handle`.
///
/// The first call asks for the required buffer length; the second fills a
/// buffer of exactly that size. `written >= needed` would mean the name grew
/// between the calls, which the caller treats as unavailable rather than
/// truncating.
#[expect(
    unsafe_code,
    reason = "GetFinalPathNameByHandleW is the only API that reports the \
              normalized spelling of an already-open capability; the handle is \
              borrowed from a live cap-std value and the buffer is sized by the \
              first call"
)]
fn final_path(handle: RawHandle) -> Option<PathBuf> {
    let flags = FILE_NAME_NORMALIZED | VOLUME_NAME_DOS;
    // SAFETY: `handle` is live for the whole call because the `Dir` or `File`
    // that owns it is alive in the caller. A null buffer with zero length asks
    // the API for the required size, which it documents.
    let needed = unsafe { GetFinalPathNameByHandleW(handle, std::ptr::null_mut(), 0, flags) };
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0_u16; usize::try_from(needed).ok()?];
    // SAFETY: the buffer holds `needed` UTF-16 units, the size the first call
    // reported, and the same live handle is used. The API writes at most that
    // many units.
    let written = unsafe { GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), needed, flags) };
    if written == 0 || written >= needed {
        return None;
    }
    buffer.truncate(usize::try_from(written).ok()?);
    Some(PathBuf::from(OsString::from_wide(&buffer)))
}
