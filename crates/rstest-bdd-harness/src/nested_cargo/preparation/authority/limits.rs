//! The traversal bound of the operating system's path lookup.
//!
//! The capability walk resolves a symbolic link one component at a time. The
//! baseline let the operating system resolve a whole path at once, so the
//! limit on how many links a path may traverse came from the operating system:
//! 40 on Linux, and XNU's `MAXSYMLINKS` of 32 on macOS. Raising the walk's
//! bound on macOS would accept a chain the baseline refuses, and lowering it
//! on Linux would refuse one the baseline accepts.
//!
//! `std::fs::canonicalize` is not the same baseline everywhere: on macOS
//! `realpath` permits one more link than the kernel lookup does. Both limits
//! are therefore named here, and each caller uses the one its baseline used.

/// The number of symbolic links the operating system's path lookup follows.
///
/// This is the bound for a baseline that resolved the whole path through the
/// kernel, such as `std::fs::metadata` or `std::fs::read_to_string`. Linux
/// follows 40 links; macOS follows 32 (XNU's `MAXSYMLINKS`). The macOS value
/// is taken from the XNU source, as no macOS host is available here. Other
/// targets keep 40 as a finite bound.
#[cfg(target_os = "macos")]
pub(in crate::nested_cargo::preparation) const MAX_SYMLINK_TRAVERSALS: usize = 32;
/// See the macOS declaration for why each platform value is this limit.
#[cfg(not(target_os = "macos"))]
pub(in crate::nested_cargo::preparation) const MAX_SYMLINK_TRAVERSALS: usize = 40;

/// The number of symbolic links `std::fs::canonicalize` follows.
///
/// On Linux `realpath` and the kernel share the 40-link limit. Apple's
/// `realpath` checks `symlinks++ > MAXSYMLINKS` after incrementing, so with
/// `MAXSYMLINKS` 32 it resolves 33 links before refusing the next one. A path
/// baseline that used `std::fs::canonicalize` therefore kept one more link on
/// macOS than the kernel lookup did. The macOS value follows the Apple
/// `realpath` source, not a run on a macOS host.
#[cfg(target_os = "macos")]
pub(in crate::nested_cargo::preparation) const MAX_CANONICALIZE_TRAVERSALS: usize = 33;
/// See the macOS declaration for why each platform value is this limit.
#[cfg(not(target_os = "macos"))]
pub(in crate::nested_cargo::preparation) const MAX_CANONICALIZE_TRAVERSALS: usize = 40;
