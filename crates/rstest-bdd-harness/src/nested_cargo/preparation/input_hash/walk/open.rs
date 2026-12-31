//! Opening an entry's containing directory capability without resetting its
//! link budget.
//!
//! Split from the walk so the walk keeps its hashing rules in one readable
//! file. The baseline looked a named root up as one complete path, so the
//! links in an ancestor path, the entry's own link and the links in its target
//! shared one lookup budget. Resolving the ancestor path here, under the
//! kernel-bound resolver, and reporting the count it consumed lets the walk
//! continue from it without reopening a replaceable logical path.

use std::{ffi::OsString, io, path::Path};

use cap_std::fs::Dir;

use crate::nested_cargo::preparation::authority;

/// Open the directory holding `path`, with the entry's own name and the links
/// its ancestor path followed.
///
/// A root spelled with a trailing `..` has no final component, so it cannot be
/// split into a capability and a name. It is resolved first and then treated as
/// an entry named `.` below itself, which lets the same walk classify and
/// descend it without a special path type.
pub(super) fn open_entry(path: &Path) -> io::Result<(Dir, OsString, usize)> {
    // Splitting a root into its parent and final name would forget that the
    // caller spelled it as a directory. On Unix the operating system refuses
    // both `file/` and `file/.`; Windows refuses `file/` but cancels a final
    // `.` lexically and accepts `file/.` as the file. Either way a link spelled
    // with a trailing separator is followed to the directory it names, so
    // resolving the whole path keeps those answers. The no-final-component case
    // (a root ending in `..`) needs the same treatment.
    if path.file_name().is_some() && !authority::requires_directory(path) {
        return open_named_entry(path);
    }
    // The baseline looked this path up with `std::fs::symlink_metadata` and
    // `std::fs::read_dir`, so the resolution keeps the kernel's link bound.
    // The count includes every link in the path, so a link reached through
    // this directory continues from it under the same lookup budget. The
    // capability comes from the resolution's own walk, not a directory
    // reopened by the resolved spelling.
    let mut traversals = 0;
    let directory = authority::resolve_dir_counting(path, &mut traversals)?;
    Ok((directory, OsString::from("."), traversals))
}

/// Open the parent of a named root while keeping the whole path's link budget.
///
/// The baseline handed the complete path to `std::fs::metadata`, so symbolic
/// links in the ancestor path and the entry itself shared one lookup budget.
/// Opening the parent and resolving the entry separately would reset that
/// budget at the final name. The ancestor path is resolved through the
/// kernel-bounded resolver here and the count it consumed travels into the
/// entry, where the entry's own link and target continue from it. The
/// capability the entry is read through is the resolved parent handle, not a
/// reopened logical path.
fn open_named_entry(path: &Path) -> io::Result<(Dir, OsString, usize)> {
    let mut traversals = 0;
    let authority::ResolvedParent { directory, name } =
        authority::resolve_parent_counting(path, &mut traversals)?;
    Ok((directory, name, traversals))
}
