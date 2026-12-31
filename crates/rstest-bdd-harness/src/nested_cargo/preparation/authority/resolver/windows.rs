//! The operating system's spelling and volume root for an open Windows handle.
//!
//! Component arithmetic resolves links and collapses `.` and `..`, but it
//! cannot reproduce the two normalizations the volume owns: the on-disk case of
//! a name and the long form of an 8.3 short name. `std::fs::canonicalize`
//! reports both because it asks the handle; the preparation may not call it,
//! so this module asks the same API with the handle cap-std already holds.
//!
//! The path is opened through the capability that already holds its parent, so
//! the call adds no authority: it only asks the operating system to name a
//! handle the walk had already reached. The normalized query returns a result
//! whose failure falls back to the component spelling, because a normalized
//! name is an improvement to the digest's fidelity, not a reason to refuse a
//! readable tree. The volume-root query is different: a Windows root-relative
//! symbolic-link target (`\data\file`) cannot be resolved without it, so its
//! failure is propagated.

use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, RawHandle},
    },
    path::{Path, PathBuf},
};

use cap_std::fs::Dir;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_NAME_NORMALIZED,
    FILE_NAME_OPENED,
    GetFinalPathNameByHandleW,
    VOLUME_NAME_DOS,
    VOLUME_NAME_GUID,
};

use super::{open_dir, split_volume, verbatim_spelling};

/// Ask for the normalized path with the DOS drive or UNC volume name.
const NORMALIZED_DOS: u32 = FILE_NAME_NORMALIZED | VOLUME_NAME_DOS;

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
            .and_then(|root| final_path(root.as_raw_handle(), NORMALIZED_DOS).ok()),
    };
    normalized.unwrap_or_else(|| verbatim_spelling(resolved.to_path_buf()))
}

/// Open `name` through `parent` and ask the operating system for its path.
fn normalized_below(parent: &Dir, name: &OsStr) -> Option<PathBuf> {
    if let Ok(directory) = parent.open_dir(name) {
        return final_path(directory.as_raw_handle(), NORMALIZED_DOS).ok();
    }
    let file = parent.open(name).ok()?;
    final_path(file.as_raw_handle(), NORMALIZED_DOS).ok()
}

/// The root of the volume holding `directory`, read from its open handle.
///
/// A root-relative target names a path from the root of the volume containing
/// the link, so the root must come from the handle the walk already holds
/// rather than from a logical path a replacement could occupy. The normalized
/// DOS spelling is tried first because it resolves a handle reached through a
/// link or junction to the volume the object actually lives on; the opened
/// spelling avoids the per-component normalized queries SMB may refuse; and a
/// volume without a drive letter or share falls back to its GUID path.
///
/// # Errors
///
/// Returns the last operating system error when no volume name can be
/// obtained, and [`io::ErrorKind::InvalidData`] when a returned path has no
/// volume root.
pub(in crate::nested_cargo::preparation) fn volume_root(directory: &Dir) -> io::Result<PathBuf> {
    let handle = directory.as_raw_handle();
    let attempts = [
        FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
        FILE_NAME_OPENED | VOLUME_NAME_DOS,
        FILE_NAME_OPENED | VOLUME_NAME_GUID,
        FILE_NAME_NORMALIZED | VOLUME_NAME_GUID,
    ];
    let mut last_error = None;
    for flags in attempts {
        match volume_root_for(handle, flags) {
            Ok(root) => return Ok(root),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("no volume name could be read")))
}

/// Ask for `handle`'s path under `flags` and split off its volume root.
fn volume_root_for(handle: RawHandle, flags: u32) -> io::Result<PathBuf> {
    let path = final_path(handle, flags)?;
    split_volume(&path)
        .map(|(volume, _)| volume)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("handle path {} has no volume root", path.display()),
            )
        })
}

/// Ask the operating system for `handle`'s final path under `flags`.
///
/// The first call asks for the required buffer length; the second fills a
/// buffer of exactly that size. `written >= needed` would mean the name grew
/// between the calls, which is a refusal rather than a truncated path.
///
/// # Errors
///
/// Returns the operating system's error when either call declines, and
/// [`io::ErrorKind::InvalidData`] when the required length cannot be
/// represented or the name grew between the calls.
#[expect(
    unsafe_code,
    reason = "GetFinalPathNameByHandleW is the only API that reports the \
              normalized spelling or volume root of an already-open capability; \
              the handle is borrowed from a live cap-std value and the buffer is \
              sized by the first call"
)]
fn final_path(handle: RawHandle, flags: u32) -> io::Result<PathBuf> {
    // SAFETY: `handle` is live for the whole call because the `Dir` or `File`
    // that owns it is alive in the caller. A null buffer with zero length asks
    // the API for the required size, which it documents.
    let needed = unsafe { GetFinalPathNameByHandleW(handle, std::ptr::null_mut(), 0, flags) };
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    let capacity = usize::try_from(needed).map_err(|_| length_overflow())?;
    let mut buffer = vec![0_u16; capacity];
    // SAFETY: the buffer holds `needed` UTF-16 units, the size the first call
    // reported, and the same live handle is used. The API writes at most that
    // many units.
    let written = unsafe { GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), needed, flags) };
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    if written >= needed {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "final path grew between the length query and the read",
        ));
    }
    let length = usize::try_from(written).map_err(|_| length_overflow())?;
    buffer.truncate(length);
    Ok(PathBuf::from(OsString::from_wide(&buffer)))
}

/// The error a path length that does not fit in `usize` reports.
fn length_overflow() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "final path length overflow")
}

/// `path`'s components without its root or prefix, reversed for the stack.
///
/// A root-relative target's marker names the volume root the walk has already
/// anchored on; queueing the marker as a component name would ask the
/// capability for a component that cannot exist below it.
pub(super) fn reversed_below_root(path: &Path) -> Vec<OsString> {
    use std::path::Component;

    path.components()
        .rev()
        .filter(|component| !matches!(component, Component::Prefix(_) | Component::RootDir))
        .map(|part| part.as_os_str().to_os_string())
        .collect()
}
