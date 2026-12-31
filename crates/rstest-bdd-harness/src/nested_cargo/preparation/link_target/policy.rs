//! How the final component of a link target is classified.
//!
//! Split from the resolver so the parent file stays within the line budget.
//! The walk carries these decisions with it: whether a trailing separator or
//! final `.` requires a directory, whether the target names a directory to
//! open or to leave as a name below its parent, and on Unix whether a final
//! `.` asks the operating system to search the directory it follows.

use std::path::Path;

use super::{super::authority, parts::ends_with_dot};

/// How a resolved final directory is returned to the caller.
///
/// Most callers walk the target's contents and therefore want the directory
/// open as a capability. A caller that reads the target as a file must open
/// the directory itself, with the same read access
/// `std::fs::read_to_string` used, because on Linux a directory capability is
/// opened with `O_PATH` and needs no permission on the directory. The walk
/// carries this form alongside its state so every step answers in one shape.
#[derive(Clone, Copy)]
pub(super) enum DirectoryTarget {
    /// Open the final directory as a capability.
    Opened,
    /// Leave the final directory as a name below its open parent.
    Named,
}

/// How the final component of a relative target is classified.
///
/// A trailing separator or final `.` requires a directory, a final `.` also
/// requires search permission through it on Unix, and a final directory is
/// returned in the form the caller asked for. Holding the decisions together
/// keeps the walk's entry points within four parameters.
#[derive(Clone, Copy)]
pub(super) struct FinalPolicy {
    /// Whether a trailing separator or final `.` requires a directory.
    pub(super) wants_directory: bool,
    /// Whether a final directory is opened or named below its parent.
    pub(super) directory_target: DirectoryTarget,
    /// Whether the target ends in a `.` component on Unix, whatever the caller
    /// asked for.
    ///
    /// Resolving `.` searches the directory it follows and requires it to be
    /// a directory, so a readable but non-searchable directory target spelled
    /// `locked/.` is `EACCES` while `locked` alone reads far enough to be
    /// `EISDIR`. The component list drops `.`, so the flag carries it to the
    /// final classification, where the directory is searched through the
    /// handle already opened. A named read then returns that handle, so the
    /// `.` read stays bound to the checked directory instead of reopening a
    /// replaceable name.
    pub(super) ends_with_dot: bool,
}

impl FinalPolicy {
    /// Build the policy for `target`, recording whether it asks for a directory.
    ///
    /// `requires_directory` is recorded before `Path::components` normalizes a
    /// trailing separator or final `.` away, so `file/` stays a refusal.
    pub(super) fn for_target(target: &Path, directory_target: DirectoryTarget) -> Self {
        Self {
            wants_directory: authority::requires_directory(target),
            directory_target,
            ends_with_dot: ends_with_dot(target),
        }
    }
}
