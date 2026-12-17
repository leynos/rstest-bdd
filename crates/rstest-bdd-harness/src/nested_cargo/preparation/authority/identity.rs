//! Directory identity for the input walk's cycle check, taken from the handle.
//!
//! The walk compares each directory it enters against the ones already on its
//! stack so a link back into an ancestor is cut rather than followed for ever.
//! Comparing logical paths would compare where a directory was named rather
//! than the directory a capability reaches: a directory renamed after its
//! handle was opened would appear to be a different directory at its old path,
//! and a replacement there would appear to be the one already on the stack.
//! The operating system's file identity travels with the open handle, so the
//! answer stays bound to the tree the walk actually read.
//!
//! Unix exposes the device and inode through ordinary metadata. Windows
//! exposes the volume serial number and file index only through
//! `GetFileInformationByHandle` on stable Rust, so the handle cap-std already
//! holds is queried directly. Platforms without either fall back to the
//! canonical path, which is the only identity they offer.

use std::{io, path::Path};

use cap_std::fs::Dir;

/// The identity of a directory reached through an open capability.
///
/// The value is compared, never hashed, so the digest still depends on the
/// checkout and not on where or on which filesystem it lives.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::nested_cargo::preparation) struct DirectoryIdentity {
    /// The device holding the directory.
    device: u64,
    /// The directory's inode on that device.
    inode: u64,
}

/// See the Unix definition; Windows lacks a portable metadata field pair.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::nested_cargo::preparation) struct DirectoryIdentity {
    /// The volume holding the directory.
    volume: u32,
    /// The directory's file index on that volume.
    index: u64,
}

/// See the Unix definition; other platforms fall back to the canonical path.
#[cfg(not(any(unix, windows)))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(in crate::nested_cargo::preparation) struct DirectoryIdentity {
    /// The canonical path the capability was reached by.
    resolved: std::path::PathBuf,
}

/// The identity of `directory`, which is open as a capability.
///
/// `logical` names the directory on the caller's walk and is used only by the
/// canonical-path fallback for platforms with no file identity. The identity
/// itself comes from `directory`'s handle, so it does not change when the
/// logical path is renamed or replaced.
///
/// # Errors
///
/// Returns the operating system's error when the handle's identity cannot be
/// read. A failure is propagated rather than replaced by a weaker identity,
/// because mixing two kinds of identity would stop the cycle check recognizing
/// an ancestor and let a cyclic tree run for ever.
#[cfg(unix)]
pub(in crate::nested_cargo::preparation) fn directory_identity(
    directory: &Dir,
    _logical: &Path,
) -> io::Result<DirectoryIdentity> {
    use cap_std::fs::MetadataExt as _;

    let metadata = directory.dir_metadata()?;
    Ok(DirectoryIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
    })
}

/// See the Unix definition.
///
/// On Windows `GetFileInformationByHandle` reports the volume serial number
/// and file index for the directory handle. The API failure is an error for
/// the reason the Unix definition gives.
///
/// # Errors
///
/// As the Unix definition.
#[cfg(windows)]
pub(in crate::nested_cargo::preparation) fn directory_identity(
    directory: &Dir,
    _logical: &Path,
) -> io::Result<DirectoryIdentity> {
    let information = handle_information(directory)?;
    Ok(DirectoryIdentity {
        volume: information.dwVolumeSerialNumber,
        index: (u64::from(information.nFileIndexHigh) << 32) | u64::from(information.nFileIndexLow),
    })
}

/// Ask the operating system for `directory`'s handle information.
///
/// # Errors
///
/// Returns the operating system's error when the call declines.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "GetFileInformationByHandle is the only stable API that reports a \
              directory's volume serial number and file index from an open \
              capability; the handle is borrowed from a live cap-std value and \
              the output struct is sized by the API"
)]
fn handle_information(
    directory: &Dir,
) -> io::Result<windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION> {
    use std::os::windows::io::AsRawHandle as _;

    use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandle;

    let mut information =
        windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION::default();
    let handle = directory.as_raw_handle();
    // SAFETY: `handle` is live for the whole call because the `Dir` that owns
    // it is borrowed here, and `information` is a valid writable struct of the
    // size the API writes. The API reads only those two arguments.
    let succeeded = unsafe { GetFileInformationByHandle(handle, &mut information) };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(information)
}

/// See the Unix definition.
///
/// Platforms without a handle identity resolve the logical path instead; the
/// exposure this leaves on such a platform is recorded in ADR 0039.
///
/// # Errors
///
/// As [`canonical_path`](super::canonical_path).
#[cfg(not(any(unix, windows)))]
pub(in crate::nested_cargo::preparation) fn directory_identity(
    _directory: &Dir,
    logical: &Path,
) -> io::Result<DirectoryIdentity> {
    Ok(DirectoryIdentity {
        resolved: super::canonical_path(logical)?,
    })
}
