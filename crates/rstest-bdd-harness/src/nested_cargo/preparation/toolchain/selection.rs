//! How Cargo selects the compiler, mirrored for the identification probe.
//!
//! Cargo honours three selectors, and the probe applies the same ones in the
//! same order:
//!
//! 1. `RUSTC` in the nested environment.
//! 2. `CARGO_BUILD_RUSTC` in the nested environment — the environment form of the `build.rustc`
//!    configuration key.
//! 3. `build.rustc` in the nearest Cargo configuration file the build reads.
//!
//! Only when none of them selects a compiler does the probe fall back to the
//! `rustc` shipped beside the Cargo being run. Probing that fallback while the
//! build runs a compiler selected by one of the other mechanisms leaves a stamp
//! naming a compiler the build never used, so replacing the real compiler at
//! its path leaves the recorded identity unchanged — the unsoundness this
//! resolution exists to remove.
//!
//! A relative environment value is resolved against the directory the nested
//! build runs in. A relative configuration value is resolved against the
//! configuration's own anchor: the parent of the directory holding the file,
//! which is the project root for `.cargo/config.toml` and the Cargo home's
//! parent for `$CARGO_HOME/config.toml`. A bare name is searched on `PATH` in
//! both cases. These are Cargo's rules, restated here because the probe must
//! select the same executable rather than a merely plausible one.

use std::{
    ffi::{OsStr, OsString},
    fs,
    io,
    path::{Path, PathBuf},
};

use super::super::input_hash::{effective_cargo_configs_from_with, resolve_cargo_home};
use crate::nested_cargo::NestedCargoEnv;

/// The variable that selects the compiler directly.
const RUSTC_KEY: &str = "RUSTC";
/// The environment form of the `build.rustc` configuration key.
const CARGO_BUILD_RUSTC_KEY: &str = "CARGO_BUILD_RUSTC";
/// The variable that names Cargo's home directory.
const CARGO_HOME_KEY: &str = "CARGO_HOME";
/// The platform variable that names the home directory Cargo falls back to.
#[cfg(windows)]
const HOME_KEY: &str = "USERPROFILE";
/// See [`HOME_KEY`].
#[cfg(not(windows))]
const HOME_KEY: &str = "HOME";
/// The compiler's file name, used when nothing selects another.
const RUSTC_NAME: &str = "rustc";

/// The compiler the nested build will invoke.
///
/// The search order is Cargo's; see the [module documentation](self). Every
/// selector is read from the filtered environment the nested build receives,
/// not from this process's environment, so a variable the child will not see
/// cannot decide what the probe identifies.
///
/// # Errors
///
/// Returns the error when a Cargo configuration file that applies cannot be
/// inspected or parsed, or when its `build.rustc` is not a string. Refusing is
/// deliberate: guessing the compiler from a configuration the build will read
/// differently is the unsoundness this resolution exists to remove.
pub(super) fn compiler_program(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<PathBuf> {
    if let Some(configured) = environment.get(RUSTC_KEY) {
        return Ok(resolve_compiler_path(configured, working_directory));
    }
    if let Some(configured) = environment.get(CARGO_BUILD_RUSTC_KEY) {
        return Ok(resolve_compiler_path(configured, working_directory));
    }
    if let Some(configured) = configured_compiler(environment, working_directory)? {
        return Ok(configured);
    }
    Ok(default_compiler())
}

/// The compiler selected by a configuration file Cargo reads, if any.
///
/// The walk starts at the directory the nested build runs in, because that is
/// where Cargo resolves configuration from, and it uses the child's
/// `CARGO_HOME` rather than this process's: a fixture may redirect its Cargo
/// home, and the configuration there is part of what its build reads.
///
/// The first file that defines `build.rustc` wins. [`effective_cargo_configs_from_with`]
/// reports the files in Cargo's precedence order and already resolves which of
/// the two accepted names applies in each directory.
///
/// # Errors
///
/// As [`build_rustc_in`].
fn configured_compiler(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<Option<PathBuf>> {
    let cargo_home = child_cargo_home(environment, working_directory);
    let configs = effective_cargo_configs_from_with(
        working_directory,
        working_directory,
        cargo_home.as_deref().map(Path::as_os_str),
    )?;
    for config in configs {
        let Some(configured) = build_rustc_in(&config)? else {
            continue;
        };
        return Ok(Some(resolve_compiler_path(
            &configured,
            config_anchor(&config),
        )));
    }
    Ok(None)
}

/// The Cargo home the nested build resolves.
///
/// `CARGO_HOME` is read from the child environment, and a relative value is
/// re-rooted against the directory that build runs in, exactly as Cargo does.
/// When the variable is absent or empty, the default is the child's home
/// directory — the filtered environment may carry a different `HOME` — falling
/// back to this process's, which is also where the passwd entry lives.
fn child_cargo_home(environment: &NestedCargoEnv, working_directory: &Path) -> Option<PathBuf> {
    resolve_cargo_home(working_directory, environment.get(CARGO_HOME_KEY), || {
        child_home(environment)
    })
}

/// The home directory the nested build reads.
///
/// The child's own platform variable is preferred because the filtered
/// environment is what the build sees; the process's home is the fallback for
/// an environment that omitted it, and `std::env::home_dir` also supplies the
/// passwd entry on Unix.
fn child_home(environment: &NestedCargoEnv) -> Option<PathBuf> {
    environment
        .get(HOME_KEY)
        .map(PathBuf::from)
        .or_else(std::env::home_dir)
}

/// Read `build.rustc` from one configuration file.
///
/// The file is parsed as TOML rather than searched as text because Cargo's
/// configuration is TOML: the key may be written as `[build] rustc = "…"`,
/// `build.rustc = "…"`, or inside an inline table. A parser is also what makes
/// a malformed file or a non-string value an error instead of a silent "no
/// compiler here", which would fall back to a compiler the build never runs.
///
/// # Errors
///
/// Returns the read error, the parse error, or [`io::ErrorKind::InvalidData`]
/// when the key is present but not a string. Each names the file, because the
/// configuration that decides the compiler may be one the caller never named.
fn build_rustc_in(config: &Path) -> io::Result<Option<OsString>> {
    let text = fs::read_to_string(config).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "cannot read Cargo configuration {}: {error}",
                config.display()
            ),
        )
    })?;
    let document: toml::Value = toml::from_str(&text).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "cannot parse Cargo configuration {}: {error}",
                config.display()
            ),
        )
    })?;
    let Some(value) = document.get("build").and_then(|build| build.get("rustc")) else {
        return Ok(None);
    };
    let Some(configured) = value.as_str() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "`build.rustc` in Cargo configuration {} must be a string",
                config.display()
            ),
        ));
    };
    Ok(Some(OsString::from(configured)))
}

/// The directory a configuration file's relative paths are anchored to.
///
/// Cargo resolves a path in a configuration file relative to the parent of the
/// directory that holds the file, so `.cargo/config.toml` anchors at the
/// project root and `$CARGO_HOME/config.toml` anchors at the Cargo home's
/// parent. Using the file's own directory would read `tools/rustc` from
/// `.cargo/tools/rustc`, and using the command's directory would read it from
/// the fixture; either way the probe could identify a file the build never
/// runs. The empty path is the last resort for a config path with no parent,
/// which a discovered configuration cannot have.
fn config_anchor(config: &Path) -> &Path {
    config
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new(""))
}

/// The compiler used when nothing selects one.
///
/// The compiler shipped beside `env!("CARGO")` is preferred because every
/// nested command runs that Cargo. Resolving it as a path rather than through
/// the child's `PATH` keeps the choice independent of a filtered `PATH`: a
/// fixture's synthetic value would otherwise decide which compiler was
/// identified, and a test that never meant to probe a compiler would fail for
/// want of one on `PATH`. A Cargo with no sibling compiler falls back to the
/// bare name, the conventional packaging for a separately installed compiler.
fn default_compiler() -> PathBuf {
    let name = compiler_name();
    let beside_cargo = Path::new(env!("CARGO")).with_file_name(&name);
    if beside_cargo.is_file() {
        beside_cargo
    } else {
        PathBuf::from(name)
    }
}

/// Resolve a configured compiler path the way Cargo does.
///
/// An absolute path is returned unchanged. A relative one that names a
/// location is joined to `base`: the nested build's directory for an
/// environment value, or the configuration's anchor for a configuration value.
/// A bare program name — one with no path separator, which Cargo also searches
/// through `PATH` — is left alone so that lookup happens in the environment the
/// probe inherits rather than being turned into a path that does not exist.
pub(super) fn resolve_compiler_path(configured: &OsStr, base: &Path) -> PathBuf {
    let path = Path::new(configured);
    if path.is_absolute() || !names_a_location(path) {
        return path.to_path_buf();
    }
    base.join(path)
}

/// Whether `path` names a location rather than a bare program name.
///
/// Cargo treats a value with no path separator as a name to search for on
/// `PATH`. [`Path::parent`] is empty for such a name and non-empty for
/// `./tools/rustc` or `tools/rustc`, so it is the check that distinguishes the
/// two without looking at the platform's separator.
fn names_a_location(path: &Path) -> bool {
    path.parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty())
}

/// The compiler's file name, carrying Cargo's own extension.
///
/// A Rust installation that ships `cargo.exe` ships `rustc.exe` beside it, so
/// the sibling lookup has to apply the same extension. A bare `rustc` would
/// never be a file on Windows, and every probe there would take the last-resort
/// branch.
fn compiler_name() -> OsString {
    let cargo = Path::new(env!("CARGO"));
    let mut name = OsString::from(RUSTC_NAME);
    if let Some(extension) = cargo.extension() {
        name.push(".");
        name.push(extension);
    }
    name
}

#[cfg(test)]
mod tests;
