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
/// inspected or parsed, or when its `build.rustc` is not a string. Refusing is
/// deliberate: guessing the compiler from a configuration the build will read
/// differently is the unsoundness this resolution exists to remove.
pub(super) fn compiler_program(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<PathBuf> {
    let configured = configured_compiler(environment, working_directory)?;
    if let Some(configured) = utf8_selector(environment.get_environment_key(RUSTC_KEY)) {
        return Ok(resolve_direct_compiler_path(configured, working_directory));
    }
    if let Some(configured) = utf8_selector(environment.get(CARGO_BUILD_RUSTC_KEY)) {
        return Ok(resolve_config_compiler_path(configured, working_directory));
    }
    Ok(configured.unwrap_or_else(default_compiler))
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

/// The compiler selected by a configuration file Cargo reads, if any.
///
/// The walk starts at the directory the nested build runs in, because that is
/// where Cargo resolves configuration from, and it uses the child's
/// `CARGO_HOME` rather than this process's: a fixture may redirect its Cargo
/// home, and the configuration there is part of what its build reads.
///
/// The first file that defines `build.rustc` wins, but every applicable file is
/// parsed. Cargo loads the whole hierarchy, so a malformed ancestor must be an
/// error even when a nearer file supplies the value; stopping at the first
/// match would let the probe record a compiler for a build that cannot load
/// its configuration.
///
/// [`effective_cargo_configs_from_with`] reports the files in Cargo's
/// precedence order and already resolves which of the two accepted names
/// applies in each directory.
///
/// # Errors
///
/// As [`build_rustc_in`], plus [`child_cargo_home`] when the environment names
/// no Cargo home.
fn configured_compiler(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<Option<PathBuf>> {
    let cargo_home = child_cargo_home(environment, working_directory)?;
    let configs = effective_cargo_configs_from_with(
        working_directory,
        working_directory,
        cargo_home.as_deref().map(Path::as_os_str),
    )?;
    let mut selected = None;
    for config in configs {
        let Some(configured) = build_rustc_in(&config)? else {
            continue;
        };
        if selected.is_none() {
            selected = Some(resolve_config_compiler_path(
                &configured,
                config_anchor(&config),
            ));
        }
    }
    Ok(selected)
}

/// The Cargo home the nested build resolves.
///
/// `CARGO_HOME` is read from the child environment, and a relative value is
/// re-rooted against the directory that build runs in, exactly as Cargo does.
/// When the variable is absent or empty, the default is the child's home
/// directory.
///
/// # Errors
///
/// Returns an error when the child names neither `CARGO_HOME` nor its platform
/// home variable and this process also has no home variable to stand in. The
/// child would then fall back to its account entry, which this process cannot
/// read; guessing from an unrelated home could select a different compiler.
fn child_cargo_home(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<Option<PathBuf>> {
    if let Some(explicit) = environment
        .get_environment_key(CARGO_HOME_KEY)
        .filter(|value| !value.is_empty())
    {
        return Ok(resolve_cargo_home(
            working_directory,
            Some(explicit),
            || None,
        ));
    }
    Ok(child_home(environment)?.map(|home| home.join(".cargo")))
}

/// The home directory the nested build reads.
///
/// The child's own platform variable is authoritative because the filtered
/// environment is what the build sees. On Windows, Cargo treats `USERPROFILE`
/// as set only when it is non-empty and otherwise uses the OS profile folder.
/// This process cannot read the child's OS profile independently of its own
/// `USERPROFILE`, so an absent or empty value refuses rather than consulting
/// an unrelated parent value. On Unix, Cargo falls back to the child's passwd
/// entry, which this process cannot read; when the child omits the variable
/// and this process has one, the two accounts can differ, so the resolution
/// refuses rather than choosing the wrong configuration tree. When this
/// process also has no home variable, [`std::env::home_dir`] resolves the same
/// passwd entry the child would.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] when the child names no usable home
/// and this process cannot establish the same one, naming the variables the
/// environment must supply.
#[cfg(windows)]
fn child_home(environment: &NestedCargoEnv) -> io::Result<Option<PathBuf>> {
    match environment.get_environment_key(HOME_KEY) {
        Some(home) if !home.is_empty() => Ok(Some(PathBuf::from(home))),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "the nested environment sets neither {CARGO_HOME_KEY} nor a non-empty \
                 {HOME_KEY}, so Cargo's configuration home cannot be established for the \
                 child; set one of them for the nested build"
            ),
        )),
    }
}

/// See the Windows variant for the platform rule.
///
/// # Errors
///
/// As the Windows variant.
#[cfg(not(windows))]
fn child_home(environment: &NestedCargoEnv) -> io::Result<Option<PathBuf>> {
    if let Some(home) = environment.get_environment_key(HOME_KEY) {
        return Ok(Some(PathBuf::from(home)));
    }
    if std::env::var_os(HOME_KEY).is_none() {
        return Ok(std::env::home_dir());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "the nested environment sets neither {CARGO_HOME_KEY} nor {HOME_KEY}, so Cargo's \
             configuration home cannot be reproduced; set one of them for the nested build"
        ),
    ))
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
