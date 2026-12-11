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
//! `rustc` shipped beside the Cargo being run. That fallback is the probe's own
//! choice for identifying a normal installation; it is not a claim about
//! Cargo's general selection, which resolves a bare `rustc` through `PATH`
//! (subject to its rustup optimization). Probing the sibling while the build
//! runs a compiler selected by one of the mechanisms above would leave a stamp
//! naming a compiler the build never used, so replacing the real compiler at
//! its path leaves the recorded identity unchanged — the unsoundness this
//! resolution exists to remove.
//!
//! A selector value Cargo cannot read as UTF-8 is ignored, because Cargo's
//! environment snapshot keeps only UTF-8 entries and its tool lookup falls
//! through to the configuration. The configuration hierarchy is parsed in full
//! even when an environment selector wins, because Cargo loads every
//! applicable file and fails on a malformed one.
//!
//! Cargo also applies the merged `[env]` configuration to the `rustc -vV`
//! invocation it uses for its own fingerprint, so the probe returns those
//! values alongside the compiler. See [`config`] for the merge rules.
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
    io,
    path::{Path, PathBuf},
};

use crate::nested_cargo::NestedCargoEnv;

mod config;

use config::configuration;

/// The variable that selects the compiler directly.
const RUSTC_KEY: &str = "RUSTC";
/// The environment form of the `build.rustc` configuration key.
const CARGO_BUILD_RUSTC_KEY: &str = "CARGO_BUILD_RUSTC";
/// The compiler's file name, used when nothing selects another.
const RUSTC_NAME: &str = "rustc";

/// What the probe needs from Cargo's selection.
#[derive(Debug)]
pub(super) struct Selection {
    /// The compiler the nested build will invoke.
    pub(super) compiler: PathBuf,
    /// The merged `[env]` values Cargo applies to its `rustc -vV` invocation.
    pub(super) environment: Vec<(OsString, OsString)>,
}

/// Resolve the compiler and the configuration environment the probe applies.
///
/// Every selector is read from the filtered environment the nested build
/// receives, not from this process's environment, so a variable the child will
/// not see cannot decide what the probe identifies.
///
/// Cargo's environment snapshot keeps only entries whose value is valid UTF-8,
/// and its tool lookup ignores a non-UTF-8 `RUSTC` and falls through to the
/// configuration. A non-UTF-8 selector value is therefore ignored here too;
/// accepting it would identify a compiler the build never runs.
///
/// The direct `RUSTC` lookup follows the OS's case rule, while
/// `CARGO_BUILD_RUSTC` is a typed configuration value and Cargo's configuration
/// environment lookup is case-sensitive even on Windows. The two lookup forms
/// are therefore kept apart; treating the config variable case-insensitively
/// would let a spelling Cargo ignores select the probe's compiler.
///
/// The configuration hierarchy is read even when an environment selector
/// wins, because Cargo loads every applicable file and a malformed one fails
/// the build. Reporting it only when the configuration decides the compiler
/// would let the probe write a stamp for a build that cannot start.
///
/// # Errors
///
/// Returns the error when a Cargo configuration file that applies cannot be
/// inspected or parsed, when `build.rustc` or an `[env]` value has the wrong
/// shape, when `[env]` names a key Cargo refuses, or when the environment
/// names no reproducible Cargo home. Refusing is deliberate: guessing the
/// compiler or its environment from a configuration the build will read
/// differently is the unsoundness this resolution exists to remove.
pub(super) fn select(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<Selection> {
    let configuration = configuration(environment, working_directory)?;
    let compiler =
        if let Some(configured) = utf8_selector(environment.get_environment_key(RUSTC_KEY)) {
            resolve_direct_compiler_path(configured, working_directory)
        } else if let Some(configured) = utf8_selector(environment.get(CARGO_BUILD_RUSTC_KEY)) {
            resolve_config_compiler_path(configured, working_directory)
        } else {
            configuration.compiler.unwrap_or_else(default_compiler)
        };
    let extra_environment = configuration
        .environment
        .into_iter()
        .filter(|(key, setting)| setting.force || environment.get_environment_key(key).is_none())
        .map(|(key, setting)| (OsString::from(key), setting.resolved()))
        .collect();
    Ok(Selection {
        compiler,
        environment: extra_environment,
    })
}

/// The compiler the nested build will invoke, for the resolver's own cases.
///
/// Test-only: production reaches [`select`] so the configuration environment
/// is available to the probe as well as the compiler.
#[cfg(test)]
pub(super) fn compiler_program(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<PathBuf> {
    select(environment, working_directory).map(|selection| selection.compiler)
}

/// A selector value Cargo can read.
///
/// Cargo's configuration environment snapshot keeps only UTF-8 entries, and
/// its `maybe_get_tool` calls `to_str` on `RUSTC`; a non-UTF-8 value is absent
/// as far as selection is concerned. Filtering here rather than erroring
/// reproduces that fall-through.
fn utf8_selector(value: Option<&OsStr>) -> Option<&OsStr> {
    value.filter(|value| value.to_str().is_some())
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
    if super::super::authority::is_file(&beside_cargo) {
        beside_cargo
    } else {
        PathBuf::from(name)
    }
}

/// Resolve a direct `RUSTC` value the way Cargo does.
///
/// Cargo's `maybe_get_tool` treats a value as relative when it contains either
/// separator — `/` or `\` — on every platform, and joins it to the command's
/// directory. A value with neither is a name to search for on `PATH`. The
/// direct environment variable is the only selector Cargo resolves this way.
pub(super) fn resolve_direct_compiler_path(configured: &OsStr, base: &Path) -> PathBuf {
    resolve_path_where(configured, base, |text| text.contains(['/', '\\']))
}

/// Resolve a configuration-derived compiler value the way Cargo does.
///
/// Cargo's `string_to_path`, used for `build.rustc` and its
/// `CARGO_BUILD_RUSTC` form, treats the backslash as a separator only on
/// Windows. On Unix a backslash-only value is a program name to search for on
/// `PATH`, not a relative path; joining it to the configuration's anchor would
/// identify a different executable.
pub(super) fn resolve_config_compiler_path(configured: &OsStr, base: &Path) -> PathBuf {
    resolve_path_where(configured, base, |text| {
        text.contains('/') || (cfg!(windows) && text.contains('\\'))
    })
}

/// Join a relative location to `base`, leaving a bare name for `PATH`.
fn resolve_path_where(
    configured: &OsStr,
    base: &Path,
    names_location: impl Fn(&str) -> bool,
) -> PathBuf {
    let path = Path::new(configured);
    if path.is_absolute() || !names_location(&path.to_string_lossy()) {
        return path.to_path_buf();
    }
    base.join(path)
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
