//! Path-component helpers for the capability resolvers.
//!
//! The component resolver and the shared link-target resolver both take a path
//! apart in the same way: record whether a trailing separator or final `.`
//! requires a directory, split an absolute path at its volume root, and reverse
//! the remaining components for a stack. Keeping these spelling rules together
//! gives every resolver one answer and keeps the walkers short.

use std::{
    ffi::OsString,
    io,
    path::{Component, Path, PathBuf},
};

/// Whether `path` spells its final component in a way that requires a
/// directory.
///
/// A trailing separator and (on Unix) a final `.` component ask the operating
/// system for a directory, and [`Path::components`] normalizes both away, so
/// the resolver records the requirement before taking the path apart. Windows
/// cancels a final `.` lexically, so there it imposes no requirement. On
/// Windows both separators count. A final `..` needs no record of its own: its
/// preceding component is opened while other components remain, which refuses
/// a file there with `NotADirectory` already. The input walk asks the same
/// question about a root before splitting it into a parent and a name, so a
/// root spelled `file/` or `file/.` keeps the refusal the operating system
/// applies.
pub(in crate::nested_cargo::preparation) fn requires_directory(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    let is_separator = |byte: u8| byte == b'/' || (cfg!(windows) && byte == b'\\');
    let Some(&last) = bytes.last() else {
        return false;
    };
    if is_separator(last) {
        return true;
    }
    if last != b'.' {
        return false;
    }
    // Win32 resolves a final `.` lexically before the filesystem sees it, so
    // `file\.` names the file and canonicalize succeeds; Unix asks for a
    // directory and refuses it.
    if cfg!(windows) {
        return false;
    }
    // `None` here means the path is exactly `.`.
    bytes
        .len()
        .checked_sub(2)
        .is_none_or(|index| bytes.get(index).is_some_and(|byte| is_separator(*byte)))
}

/// Prefix `path` with the Windows verbatim marker when it carries a root.
///
/// A path that is already verbatim, or whose prefix is a device namespace, is
/// returned unchanged: those spellings are not the ones `canonicalize`
/// produces, but rewriting them would be a guess.
#[cfg(windows)]
pub(super) fn verbatim_spelling(path: PathBuf) -> PathBuf {
    use std::path::Prefix;

    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let mut verbatim = match prefix.kind() {
        Prefix::VerbatimDisk(_) | Prefix::VerbatimUNC(..) => return path,
        Prefix::Disk(letter) => PathBuf::from(format!(r"\\?\{}:\", letter as char)),
        Prefix::UNC(server, share) => {
            let mut root = PathBuf::from(r"\\?\UNC");
            root.push(server);
            root.push(share);
            root
        }
        Prefix::Verbatim(_) | Prefix::DeviceNS(_) => return path,
    };
    for component in components {
        // The disk and UNC roots above already carry the separator that
        // follows the volume name.
        if !matches!(component, Component::RootDir) {
            verbatim.push(component.as_os_str());
        }
    }
    verbatim
}

/// Split `absolute` into its volume root and the components below it.
///
/// The root is what a capability can be opened on without naming any directory
/// above it: `/` on Unix, `C:\` or a UNC share root on Windows. `None` means
/// the path is not rooted, which [`std::path::absolute`] makes impossible for
/// the paths this function is given.
pub(in crate::nested_cargo::preparation) fn split_volume(
    absolute: &Path,
) -> Option<(PathBuf, Vec<OsString>)> {
    let mut root = PathBuf::new();
    let mut rest = Vec::new();
    let mut components = absolute.components();
    for component in components.by_ref() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                root.push(component.as_os_str());
            }
            _ => {
                rest.push(component.as_os_str().to_os_string());
                rest.extend(components.map(|component| component.as_os_str().to_os_string()));
                break;
            }
        }
    }
    (!root.as_os_str().is_empty()).then_some((root, rest))
}

/// The error a path with too many symbolic links reports.
///
/// A path past the traversal bound must fail as the operating system fails
/// it: callers that inspect `raw_os_error` (or render the error) see `ELOOP`
/// (`raw_os_error() == Some(40)` on Linux) rather than a synthetic `Other`
/// error. `io::ErrorKind::FilesystemLoop` would name this precisely, but it
/// is still unstable on the pinned toolchain; the raw code keeps the stable
/// classification and message the operating system gives the same refusal.
///
/// Unix builds map `rustix::io::Errno::LOOP` to the platform's `ELOOP`;
/// Windows builds use the operating system's unresolved-reparse-point code
/// (`ERROR_CANT_RESOLVE_FILENAME`), which `std` decodes as the loop kind, so
/// the error matches the baseline there too. Other targets have no platform
/// code, so the error keeps the `Other` kind with the conventional message.
#[cfg(unix)]
pub(in crate::nested_cargo::preparation) fn loop_error() -> io::Error {
    rustix::io::Errno::LOOP.into()
}

/// See the Unix definition.
#[cfg(windows)]
pub(in crate::nested_cargo::preparation) fn loop_error() -> io::Error {
    i32::try_from(windows_sys::Win32::Foundation::ERROR_CANT_RESOLVE_FILENAME).map_or_else(
        |_| io::Error::other("too many levels of symbolic links"),
        io::Error::from_raw_os_error,
    )
}

/// See the Unix definition.
#[cfg(not(any(unix, windows)))]
pub(in crate::nested_cargo::preparation) fn loop_error() -> io::Error {
    io::Error::other("too many levels of symbolic links")
}

/// The error reading a directory in place of a stamp file reports.
///
/// `std::fs::read_to_string` reports the operating system's refusal to read a
/// directory as a file: `EISDIR` (`raw_os_error() == Some(21)` on Linux) on
/// Unix. On Windows the baseline opens the directory without
/// `FILE_FLAG_BACKUP_SEMANTICS`, which `CreateFileW` refuses with
/// `ERROR_ACCESS_DENIED`. Reading through a capability does not reach that
/// kernel refusal for an outward stamp link: the link is resolved from the
/// opened directory handle by `preparation::link_target`, which learns the
/// target is a directory. The refusal is therefore built here with the
/// platform code and message callers inspect. Other targets use the stable
/// `IsADirectory` kind.
#[cfg(unix)]
pub(in crate::nested_cargo::preparation) fn is_a_directory() -> io::Error {
    rustix::io::Errno::ISDIR.into()
}

/// See the Unix definition.
#[cfg(windows)]
pub(in crate::nested_cargo::preparation) fn is_a_directory() -> io::Error {
    i32::try_from(windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED).map_or_else(
        |_| io::Error::from(io::ErrorKind::IsADirectory),
        io::Error::from_raw_os_error,
    )
}

/// See the Unix definition.
#[cfg(not(any(unix, windows)))]
pub(in crate::nested_cargo::preparation) fn is_a_directory() -> io::Error {
    io::Error::from(io::ErrorKind::IsADirectory)
}

/// The error creating a path that already has a non-directory entry reports.
///
/// `std::fs::create_dir_all` reports the operating system's `EEXIST` from
/// `mkdir` when the final component exists and is not a directory, and the
/// same code when an intermediate component is a dangling symbolic link: the
/// link entry itself exists, but its target cannot be created under. Creation
/// through a capability does not call `mkdir` on such an entry, so the
/// refusal is built here with the same raw code and platform message. Unix
/// maps `rustix::io::Errno::EXIST`; Windows uses `ERROR_ALREADY_EXISTS`,
/// which `std` classifies as the same kind. Other targets use the stable
/// `AlreadyExists` kind.
#[cfg(unix)]
pub(in crate::nested_cargo::preparation) fn exists_error() -> io::Error {
    rustix::io::Errno::EXIST.into()
}

/// See the Unix definition.
#[cfg(windows)]
pub(in crate::nested_cargo::preparation) fn exists_error() -> io::Error {
    i32::try_from(windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS).map_or_else(
        |_| io::Error::from(io::ErrorKind::AlreadyExists),
        io::Error::from_raw_os_error,
    )
}

/// See the Unix definition.
#[cfg(not(any(unix, windows)))]
pub(in crate::nested_cargo::preparation) fn exists_error() -> io::Error {
    io::Error::from(io::ErrorKind::AlreadyExists)
}

/// The error creating a directory below a non-directory entry reports.
///
/// `std::fs::create_dir_all` reports the operating system's `ENOTDIR` when a
/// component on the way to the new directory is a regular file, and the same
/// code when a symbolic link in the middle of the path names a file. Unix maps
/// `rustix::io::Errno::NOTDIR`; Windows uses `ERROR_DIRECTORY`, which `std`
/// classifies as the same kind. Other targets use the stable `NotADirectory`
/// kind.
#[cfg(unix)]
pub(in crate::nested_cargo::preparation) fn not_a_directory() -> io::Error {
    rustix::io::Errno::NOTDIR.into()
}

/// See the Unix definition.
#[cfg(windows)]
pub(in crate::nested_cargo::preparation) fn not_a_directory() -> io::Error {
    i32::try_from(windows_sys::Win32::Foundation::ERROR_DIRECTORY).map_or_else(
        |_| io::Error::from(io::ErrorKind::NotADirectory),
        io::Error::from_raw_os_error,
    )
}

/// See the Unix definition.
#[cfg(not(any(unix, windows)))]
pub(in crate::nested_cargo::preparation) fn not_a_directory() -> io::Error {
    io::Error::from(io::ErrorKind::NotADirectory)
}
