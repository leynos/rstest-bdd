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

use self::{
    compiler::configured_compiler_from,
    specification::{specification_name, specification_path},
};
use super::{
    super::{super::fixture_dir, TargetSpec},
    targets::ConfiguredTarget,
};

#[path = "identity/compiler.rs"]
mod compiler;
#[path = "identity/specification.rs"]
mod specification;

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

/// The targets the tree query resolved, and the host it compiled for.
#[derive(Debug)]
pub(in crate::preparation) struct TargetSelection {
    /// One entry per requested target, in Cargo's deduplicated order.
    pub(in crate::preparation) targets: Vec<TargetSpec>,
    /// The host triple build dependencies and proc macros compile for.
    pub(in crate::preparation) host: String,
    /// The `rustc --print cfg` lines for the host.
    pub(in crate::preparation) host_cfg: Vec<String>,
}

/// Resolve the targets the tree query used and the cfg sets it applied.
///
/// The tree query applies `CARGO_BUILD_TARGET` or the configured
/// `build.target`, which may name several targets, the `host-tuple`
/// placeholder, or a target-specification file. Cargo substitutes its host
/// triple for `host-tuple` and compares platform expressions against a
/// specification's file stem, so the selection records exactly those names.
///
/// # Errors
///
/// Returns the compiler-selection error, a configured specification that
/// cannot be named, and the probe or timeout error from `rustc -vV` or
/// `rustc --print cfg`.
pub(in crate::preparation) fn target_selection(
    environment: &nested_cargo::NestedCargoEnv,
    deadline: nested_cargo::Deadline,
) -> Result<TargetSelection> {
    let compiler = compiler_program(environment)?;
    let host = host_triple(&compiler, environment, deadline)?;
    let host_cfg = print_cfg(&compiler, None, environment, deadline)?;
    let configured = super::targets::effective_target(environment)?;
    let context = ResolutionContext {
        compiler: &compiler,
        host: &host,
        host_cfg: &host_cfg,
        environment,
        deadline,
    };
    let targets = match configured.as_ref().map(ConfiguredTarget::values) {
        Some(values) => resolve_targets(values, &context)?,
        None => vec![TargetSpec {
            name: host.clone(),
            cfg: host_cfg.clone(),
        }],
    };
    Ok(TargetSelection {
        targets,
        host,
        host_cfg,
    })
}

/// The host triple the compiler reports.
fn host_triple(
    compiler: &Path,
    environment: &nested_cargo::NestedCargoEnv,
    deadline: nested_cargo::Deadline,
) -> Result<String> {
    let bound = deadline.cap(PROBE_TIMEOUT, "the host triple probe")?;
    probe_within(RUSTC, compiler, environment, bound)?
        .split_whitespace()
        .skip_while(|word| *word != "host:")
        .nth(1)
        .map(str::to_owned)
        .ok_or_else(|| {
            eyre::eyre!("`rustc -vV` printed no host line; the target cannot be identified")
        })
}
/// The compiler and host values one target resolution needs.
struct ResolutionContext<'a> {
    /// The compiler the nested build invokes.
    compiler: &'a Path,
    /// The compiler's host triple.
    host: &'a str,
    /// The host's cfg set.
    host_cfg: &'a [String],
    /// The fixture build's environment.
    environment: &'a nested_cargo::NestedCargoEnv,
    /// The caller's deadline, shared by every probe.
    deadline: nested_cargo::Deadline,
}

/// Resolve every configured target to its name and cfg set.
fn resolve_targets(values: &[String], context: &ResolutionContext<'_>) -> Result<Vec<TargetSpec>> {
    let mut targets = Vec::with_capacity(values.len());
    for value in values {
        // `host-tuple` is Cargo's placeholder for the compiling machine's
        // target; passing it to `rustc --target` would be a target name no
        // compiler knows.
        if value == "host-tuple" {
            targets.push(TargetSpec {
                name: context.host.to_owned(),
                cfg: context.host_cfg.to_vec(),
            });
            continue;
        }
        let Some(specification) = specification_path(value)? else {
            targets.push(TargetSpec {
                name: value.clone(),
                cfg: print_cfg(
                    context.compiler,
                    Some(value),
                    context.environment,
                    context.deadline,
                )?,
            });
            continue;
        };
        let name = specification_name(&specification)?;
        let argument = specification
            .to_str()
            .ok_or_else(|| eyre::eyre!("the target specification path is not valid UTF-8"))?;
        targets.push(TargetSpec {
            name,
            cfg: print_cfg(
                context.compiler,
                Some(argument),
                context.environment,
                context.deadline,
            )?,
        });
    }
    targets.sort_unstable_by(|left, right| (&left.name, &left.cfg).cmp(&(&right.name, &right.cfg)));
    targets.dedup();
    Ok(targets)
}

/// Run `rustc --print cfg` for the selected target.
fn print_cfg(
    compiler: &Path,
    target: Option<&str>,
    environment: &nested_cargo::NestedCargoEnv,
    deadline: nested_cargo::Deadline,
) -> Result<Vec<String>> {
    let bound = deadline.cap(PROBE_TIMEOUT, "the target cfg probe")?;
    let mut command = Command::new(compiler);
    command.args(["--print", "cfg"]).current_dir(fixture_dir());
    if let Some(target) = target {
        command.arg("--target").arg(target);
    }
    for (key, value) in environment.iter() {
        command.env(key, value);
    }
    let capture = nested_cargo::run_bounded_capture(&mut command, bound, usize::MAX)
        .wrap_err("running `rustc --print cfg`")?;
    if !capture.child().succeeded() {
        return Err(eyre::eyre!(
            "`rustc --print cfg` failed; the target's configuration cannot be identified ({})",
            stream_diagnostics(&capture)
        ));
    }
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(eyre::eyre!(
            "`rustc --print cfg` stdout was incomplete ({}); {}",
            capture.stdout().terminal_description(),
            stream_diagnostics(&capture)
        ));
    };
    Ok(String::from_utf8_lossy(stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Identify the Cargo and compiler pair the graph queries run with.
///
/// # Errors
///
/// Returns the probe's spawn, timeout or output error when either program
/// cannot be identified.
pub(in crate::preparation) fn toolchain_identity(
    environment: &nested_cargo::NestedCargoEnv,
    deadline: nested_cargo::Deadline,
) -> Result<String> {
    let cargo = probe(CARGO, Path::new(env!("CARGO")), environment, deadline)?;
    let rustc = probe(
        RUSTC,
        &compiler_program(environment)?,
        environment,
        deadline,
    )?;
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
    deadline: nested_cargo::Deadline,
) -> Result<String> {
    let bound = deadline.cap(PROBE_TIMEOUT, "the toolchain identity probe")?;
    probe_within(label, executable, environment, bound)
}

/// Run one bounded `-vV` probe with an explicit timeout.
fn probe_within(
    label: &str,
    executable: &Path,
    environment: &nested_cargo::NestedCargoEnv,
    timeout: Duration,
) -> Result<String> {
    let mut command = Command::new(executable);
    command.arg("-vV").current_dir(fixture_dir());
    for (key, value) in environment.iter() {
        command.env(key, value);
    }
    let capture = nested_cargo::run_bounded_capture(&mut command, timeout, usize::MAX)
        .wrap_err_with(|| format!("running `{label} -vV` at {}", executable.display()))?;
    if !capture.child().succeeded() {
        return Err(eyre::eyre!(
            "`{label} -vV` failed; the toolchain cannot be identified ({})",
            stream_diagnostics(&capture)
        ));
    }
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(eyre::eyre!(
            "`{label} -vV` stdout was incomplete ({}); {}",
            capture.stdout().terminal_description(),
            stream_diagnostics(&capture)
        ));
    };
    let text = String::from_utf8_lossy(stdout);
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| {
            line.starts_with("release:")
                || line.starts_with("commit-hash:")
                || line.starts_with("host:")
        })
        .collect();
    if kept.is_empty() {
        return Err(eyre::eyre!(concat!(
            "`{label} -vV` printed no release, commit-hash or host line; ",
            "the toolchain cannot be identified"
        )));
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
/// Describe both retained streams and their terminal reasons for diagnostics.
fn stream_diagnostics(capture: &nested_cargo::ProcessCapture) -> String {
    format!(
        "stdout ({}):\n{}\nstderr ({}):\n{}",
        capture.stdout().terminal_description(),
        String::from_utf8_lossy(capture.stdout().bytes()),
        capture.stderr().terminal_description(),
        String::from_utf8_lossy(capture.stderr().bytes()),
    )
}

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
    configured_compiler_from(&configs)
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
#[path = "identity/tests.rs"]
mod tests;
