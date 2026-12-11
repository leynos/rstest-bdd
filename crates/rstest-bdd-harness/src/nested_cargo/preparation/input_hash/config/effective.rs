//! Which configuration file Cargo reads from each searched directory.
//!
//! Cargo accepts both `config.toml` and the legacy `config`, and when both are
//! present it reads the file *without* the extension. Hashing every present
//! file is safe — a needless invalidation only costs a preparation — but
//! resolving a key from a file Cargo ignores is not: it can name a compiler the
//! build never runs, and a compiler replaced at the path the ignored file names
//! would then leave the stamp matching.
//!
//! Directory discovery lives in [`super`] because the fingerprint and the
//! resolver must search the same places. This module chooses among the accepted
//! names within each directory and reports the result in Cargo's precedence
//! order, nearest first and `$CARGO_HOME` last.

use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

use super::{config_dirs_from, config_entry_is_present};

/// The configuration files Cargo actually reads, one per directory.
///
/// The order is Cargo's: the walk from the command's directory upwards, then
/// `$CARGO_HOME`. The first file that defines a key is the one Cargo uses, so a
/// resolver reading the result in order applies the same precedence the build
/// does.
///
/// # Errors
///
/// As [`config_entry_is_present`]: a path that exists but cannot be inspected
/// is reported rather than treated as absent. Reporting it absent would let a
/// resolver fall through to another compiler while the build refused, or read a
/// configuration it could not see.
pub(crate) fn effective_cargo_configs_from_with(
    walk_root: &Path,
    working_directory: &Path,
    cargo_home: Option<&OsStr>,
) -> io::Result<Vec<PathBuf>> {
    effective_configs(config_dirs_from(walk_root, working_directory, cargo_home))
}

/// The names Cargo considers, most preferred first.
///
/// Cargo documents that when both files exist it uses the file *without* the
/// extension, so a resolver that read `config.toml` first would disagree with
/// the build exactly when a project has both.
const EFFECTIVE_ENTRIES: [&str; 2] = ["config", "config.toml"];

/// The one configuration file Cargo reads from each directory, in order.
///
/// The complement of the hashing walk in [`super`]: every present file is
/// hashed, because over-invalidation is harmless, but each directory
/// contributes at most one path here, chosen by [`EFFECTIVE_ENTRIES`].
///
/// # Errors
///
/// As [`config_entry_is_present`].
fn effective_configs(dirs: Vec<PathBuf>) -> io::Result<Vec<PathBuf>> {
    let mut effective = Vec::new();
    for directory in dirs {
        for entry in EFFECTIVE_ENTRIES {
            let path = directory.join(entry);
            if config_entry_is_present(&path)? {
                effective.push(path);
                break;
            }
        }
    }
    Ok(effective)
}
