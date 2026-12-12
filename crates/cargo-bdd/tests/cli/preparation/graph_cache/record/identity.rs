//! Identifying the toolchain the cached graph was resolved with.
//!
//! A graph key that names only files and environment variables can admit a
//! closure resolved by a compiler selected some other way: a `rustup` default
//! change sets no build variable, and a compiler replaced in place at a fixed
//! path keeps the path unchanged. Both probes are therefore run, in the
//! fixture build's working directory and environment, and their `-vV`
//! identities join the key. The compiler probe follows Cargo's selection
//! order: `RUSTC`, then the `build.rustc` configuration value and its
//! `CARGO_BUILD_RUSTC` environment alias, and finally the compiler beside
//! Cargo.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use eyre::{Context, Result};
use rstest_bdd_harness::nested_cargo;

use super::super::super::fixture_dir;

/// The Cargo probe's label.
const CARGO: &str = "cargo";
/// The compiler probe's label and conventional program name.
const RUSTC: &str = "rustc";
/// The modern variable that selects the compiler the nested build invokes.
const CARGO_BUILD_RUSTC_KEY: &str = "CARGO_BUILD_RUSTC";
/// The legacy variable that selects the compiler the nested build invokes.
const RUSTC_KEY: &str = "RUSTC";
/// Wall-clock bound on one `-vV` probe.
///
/// An honest probe is milliseconds; the bound exists to name a stalled shim
/// rather than let it hang a timed test.
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

/// Identify the Cargo and compiler pair the graph queries run with.
///
/// # Errors
///
/// Returns the probe's spawn, timeout or output error when either program
/// cannot be identified.
pub(in crate::preparation) fn toolchain_identity(
    environment: &nested_cargo::NestedCargoEnv,
) -> Result<String> {
    let cargo = probe(CARGO, Path::new(env!("CARGO")), environment)?;
    let rustc = probe(RUSTC, &compiler_program(environment)?, environment)?;
    Ok(format!("{CARGO}: {cargo}\n{RUSTC}: {rustc}"))
}

/// Run one `-vV` probe in the fixture build's environment.
///
/// The build-relevant child variables are overlaid on the inherited
/// environment rather than replacing it: a `rustup` shim reads `HOME` to find
/// its toolchains, and clearing it would fail a perfectly usable compiler. The
/// probe starts in the fixture directory, where the nested build runs and
/// where a `rust-toolchain.toml` above it is discovered.
///
/// # Errors
///
/// Returns the spawn or timeout error, a non-zero exit, or an identity that
/// names none of the release, commit-hash or host fields.
fn probe(
    label: &str,
    executable: &Path,
    environment: &nested_cargo::NestedCargoEnv,
) -> Result<String> {
    let mut command = Command::new(executable);
    command.arg("-vV").current_dir(fixture_dir());
    for (key, value) in environment.iter() {
        command.env(key, value);
    }
    let output = nested_cargo::run_bounded_with_timeout(&mut command, PROBE_TIMEOUT)
        .wrap_err_with(|| format!("running `{label} -vV` at {}", executable.display()))?;
    if !output.status.success() {
        return Err(eyre::eyre!(
            "`{label} -vV` failed; the toolchain cannot be identified"
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| {
            line.starts_with("release:")
                || line.starts_with("commit-hash:")
                || line.starts_with("host:")
        })
        .collect();
    if kept.is_empty() {
        return Err(eyre::eyre!(
            "`{label} -vV` printed no release, commit-hash or host line; the toolchain cannot be \
             identified"
        ));
    }
    Ok(kept.join(" "))
}

/// The compiler the nested build invokes, resolved as Cargo resolves it.
///
/// Cargo checks the `RUSTC` environment variable before the `build.rustc`
/// configuration value; `CARGO_BUILD_RUSTC` is that value's environment
/// alias, so it is consulted only after `RUSTC`. A configuration's
/// `build.rustc` follows, and the compiler shipped beside `env!("CARGO")` is
/// the fallback, with the bare program name for an installation that keeps it
/// elsewhere.
///
/// # Errors
///
/// Returns the configuration discovery, read or parse error.
fn compiler_program(environment: &nested_cargo::NestedCargoEnv) -> Result<PathBuf> {
    if let Some(configured) = environment.get(RUSTC_KEY) {
        return Ok(resolve_compiler_path(configured, &fixture_dir()));
    }
    if let Some(configured) = environment.get(CARGO_BUILD_RUSTC_KEY) {
        return Ok(resolve_compiler_path(configured, &fixture_dir()));
    }
    Ok(configured_compiler()?.unwrap_or_else(adjacent_compiler))
}

/// The compiler named by `build.rustc` in the discovered configuration.
///
/// The nearest configuration that names one wins, matching Cargo's merge
/// order. A relative value is resolved from the parent of the configuration's
/// `.cargo` directory, which is Cargo's rule for config-relative paths.
///
/// # Errors
///
/// Returns the configuration discovery, read or parse error.
fn configured_compiler() -> Result<Option<PathBuf>> {
    let configs = nested_cargo::cargo_config_inputs_from(&crate::workspace_root(), &fixture_dir())
        .wrap_err("discovering Cargo configuration for the compiler")?;
    for config in configs {
        let text = std::fs::read_to_string(&config)
            .wrap_err_with(|| format!("reading Cargo configuration {}", config.display()))?;
        let value: toml::Value = toml::from_str(&text)
            .wrap_err_with(|| format!("parsing Cargo configuration {}", config.display()))?;
        let Some(configured) = value
            .get("build")
            .and_then(|build| build.get("rustc"))
            .and_then(toml::Value::as_str)
        else {
            continue;
        };
        let path = Path::new(configured);
        let resolved = if path.is_absolute() || !names_a_location(path) {
            path.to_path_buf()
        } else {
            let Some(base) = config.parent().and_then(Path::parent) else {
                continue;
            };
            base.join(path)
        };
        return Ok(Some(resolved));
    }
    Ok(None)
}

/// The compiler shipped beside `env!("CARGO")`, or its bare program name.
fn adjacent_compiler() -> PathBuf {
    let name = compiler_name();
    let beside_cargo = Path::new(env!("CARGO")).with_file_name(&name);
    if beside_cargo.is_file() {
        beside_cargo
    } else {
        PathBuf::from(name)
    }
}

/// Resolve a `RUSTC` override against the fixture directory.
///
/// An absolute path and a bare program name are returned unchanged; a relative
/// path is joined to the directory the nested build runs in.
fn resolve_compiler_path(configured: &OsStr, working_directory: &Path) -> PathBuf {
    let path = Path::new(configured);
    if path.is_absolute() || !names_a_location(path) {
        return path.to_path_buf();
    }
    working_directory.join(path)
}

/// Whether `path` names a location rather than a bare program name.
fn names_a_location(path: &Path) -> bool {
    path.parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty())
}

/// The compiler's file name, carrying Cargo's own extension on Windows.
fn compiler_name() -> OsString {
    let cargo = Path::new(env!("CARGO"));
    let mut name = OsString::from(RUSTC);
    if let Some(extension) = cargo.extension() {
        name.push(".");
        name.push(extension);
    }
    name
}

// The compiler-selection precedence is observable only through the selected
// program, which the key's probe runs. The cases live beside the resolver so a
// change to the order cannot pass unobserved.
#[cfg(test)]
mod tests {
    //! Compiler-selection precedence.

    use std::{ffi::OsString, path::PathBuf};

    use rstest_bdd_harness::nested_cargo;

    use super::compiler_program;

    /// The compiler selected from the environment.
    ///
    /// Cargo checks `RUSTC` before `build.rustc`, whose environment alias is
    /// `CARGO_BUILD_RUSTC`. With both set, the build runs the `RUSTC`
    /// compiler, so an in-place replacement of that compiler must move the
    /// key.
    #[test]
    fn rustc_wins_over_the_build_rustc_alias() -> eyre::Result<()> {
        let first = std::env::temp_dir().join("first-rustc");
        let second = std::env::temp_dir().join("second-rustc");
        let fallback = std::env::temp_dir();
        let environment = nested_cargo::env_from_vars(
            vec![
                (OsString::from("RUSTC"), first.as_os_str().to_owned()),
                (
                    OsString::from("CARGO_BUILD_RUSTC"),
                    second.as_os_str().to_owned(),
                ),
            ],
            Some(fallback.as_path()),
            nested_cargo::ProfileDestination::Caller,
        )?;
        let selected = compiler_program(&environment)?;
        assert_eq!(
            selected,
            PathBuf::from(&first),
            "RUSTC must take precedence over CARGO_BUILD_RUSTC"
        );
        Ok(())
    }

    /// A `CARGO_BUILD_RUSTC` value is used when `RUSTC` is absent.
    #[test]
    fn the_build_rustc_alias_is_used_without_rustc() -> eyre::Result<()> {
        let selected_path = std::env::temp_dir().join("alias-rustc");
        let fallback = std::env::temp_dir();
        let environment = nested_cargo::env_from_vars(
            vec![(
                OsString::from("CARGO_BUILD_RUSTC"),
                selected_path.as_os_str().to_owned(),
            )],
            Some(fallback.as_path()),
            nested_cargo::ProfileDestination::Caller,
        )?;
        let selected = compiler_program(&environment)?;
        assert_eq!(
            selected,
            PathBuf::from(&selected_path),
            "CARGO_BUILD_RUSTC must select the compiler when RUSTC is unset"
        );
        Ok(())
    }
}
