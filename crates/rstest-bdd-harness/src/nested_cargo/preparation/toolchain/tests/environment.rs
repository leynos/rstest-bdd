//! Cargo's `[env]` configuration as the compiler probe applies it.
//!
//! Cargo merges the configuration tables, applies typed `CARGO_ENV_<KEY>`
//! overrides, and then runs `rustc -vV` under the result. These cases observe
//! the identity a shim reports, so they fail if the probe uses a different
//! value than Cargo would: a file value that lost a merge, a `force` that did
//! not apply, or an override that never reached the compiler. The shims are
//! shell scripts, so the cases are Unix-only.

use std::{
    ffi::OsString,
    fs,
    io,
    path::{Path, PathBuf},
};

use rstest::rstest;

use super::super::toolchain_identity;
use crate::nested_cargo::{
    ProfileDestination,
    env_from_vars,
    preparation::test_shims::write_script,
};

/// A compiler whose reported release is the `RSTEST_PROBE` variable.
fn environment_compiler(root: &Path) -> io::Result<PathBuf> {
    let compiler = root.join("rustc");
    write_script(
        &compiler,
        "printf 'release: %s\\ncommit-hash: env\\nhost: host\\n' \"$RSTEST_PROBE\"",
    )?;
    Ok(compiler)
}

/// Write `body` to `directory/.cargo/config.toml`.
fn write_config_file(directory: &Path, body: &str) -> io::Result<()> {
    let cargo = directory.join(".cargo");
    fs::create_dir_all(&cargo)?;
    fs::write(cargo.join("config.toml"), body)
}

/// A configuration whose `[env]` table sets `RSTEST_PROBE`.
fn write_probe_env(root: &Path, value: &str, force: bool) -> io::Result<()> {
    let setting = if force {
        format!("{{ value = \"{value}\", force = true }}")
    } else {
        format!("\"{value}\"")
    };
    write_config_file(root, &format!("[env]\nRSTEST_PROBE = {setting}\n"))
}

/// The identity of `compiler` with an optional child `RSTEST_PROBE`.
fn identity_with_probe(
    root: &Path,
    compiler: &Path,
    child_probe: Option<&str>,
) -> io::Result<String> {
    identity_with_probe_in(root, root, compiler, child_probe)
}

/// The identity of `compiler` probed from `working_directory`.
fn identity_with_probe_in(
    root: &Path,
    working_directory: &Path,
    compiler: &Path,
    child_probe: Option<&str>,
) -> io::Result<String> {
    let extra: Vec<(&str, &str)> = child_probe
        .map(|value| ("RSTEST_PROBE", value))
        .into_iter()
        .collect();
    identity_with_vars(root, working_directory, compiler, &extra)
}

/// The identity of `compiler` with `extra` child variables.
fn identity_with_vars(
    root: &Path,
    working_directory: &Path,
    compiler: &Path,
    extra: &[(&str, &str)],
) -> io::Result<String> {
    let mut vars = vec![
        ("RUSTC".into(), compiler.as_os_str().to_os_string()),
        (
            "CARGO_HOME".into(),
            root.join("cargo-home").into_os_string(),
        ),
    ];
    vars.extend(
        extra
            .iter()
            .map(|(key, value)| (OsString::from(*key), OsString::from(*value))),
    );
    let environment = env_from_vars(vars, Some(&root.join("target")), ProfileDestination::Caller)?;
    toolchain_identity(&environment, working_directory)
}

#[test]
fn a_configuration_env_value_reaches_the_compiler_probe() -> io::Result<()> {
    // Cargo applies the merged `[env]` table to its `rustc -vV` invocation.
    // The probe must see it, or it identifies a compiler under a different
    // environment than the one Cargo fingerprints.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = environment_compiler(&root)?;
    write_probe_env(&root, "from-config", false)?;

    let identity = identity_with_probe(&root, &compiler, None)?;
    assert!(
        identity.contains("release: from-config"),
        "the configuration environment must reach the probe: {identity}"
    );
    Ok(())
}

#[rstest]
#[case::forced(true, "from-config")]
#[case::unforced(false, "child")]
fn a_configuration_env_force_rule_decides_whether_the_child_wins(
    #[case] force: bool,
    #[case] expected: &str,
) -> io::Result<()> {
    // Cargo's `[env]` rule: `force = true` overrides a value the child already
    // receives, while a value without force yields to it. The probe must
    // report whichever value Cargo applies, not the one the table happens to
    // spell.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = environment_compiler(&root)?;
    write_probe_env(&root, "from-config", force)?;

    let identity = identity_with_probe(&root, &compiler, Some("child"))?;
    assert!(
        identity.contains(&format!("release: {expected}")),
        "force = {force} must determine the value the probe reports: {identity}"
    );
    Ok(())
}

#[test]
fn option_fields_merge_across_files_before_the_probe_runs() -> io::Result<()> {
    // Cargo merges configuration tables recursively before it reads an `[env]`
    // entry, so a nearer file's `value` keeps an ancestor's `force = true`.
    // Probing the nearer entry alone would let the child's value win and
    // record an identity Cargo never sees.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = environment_compiler(&root)?;
    write_config_file(
        &root,
        "[env]\nRSTEST_PROBE = { value = \"parent\", force = true }\n",
    )?;
    let nested = root.join("nested");
    write_config_file(&nested, "[env]\nRSTEST_PROBE = { value = \"near\" }\n")?;

    let identity = identity_with_probe_in(&root, &nested, &compiler, Some("child"))?;
    assert!(
        identity.contains("release: near"),
        "the ancestor's force must let the nearer value reach the probe: {identity}"
    );
    Ok(())
}

#[test]
fn a_typed_override_reaches_the_probe() -> io::Result<()> {
    // Cargo applies `CARGO_ENV_<KEY>` on top of the file's `[env]`, so the
    // probe must identify the compiler under the override, not the file value.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = environment_compiler(&root)?;
    write_config_file(&root, "[env]\nRSTEST_PROBE = \"file\"\n")?;

    let identity = identity_with_vars(
        &root,
        &root,
        &compiler,
        &[("CARGO_ENV_RSTEST_PROBE", "override")],
    )?;
    assert!(
        identity.contains("release: override"),
        "the typed override must reach the probe: {identity}"
    );
    Ok(())
}

#[test]
fn a_field_override_changes_the_probed_environment() -> io::Result<()> {
    // The table defines `force` as `false` and the child sets the variable;
    // Cargo's lower-case `_force` override makes the file's value win. A probe
    // that ignored the field override would record the child's identity.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = environment_compiler(&root)?;
    write_config_file(
        &root,
        "[env]\nRSTEST_PROBE = { value = \"file\", force = false }\n",
    )?;

    let identity = identity_with_vars(
        &root,
        &root,
        &compiler,
        &[
            ("CARGO_ENV_RSTEST_PROBE_force", "true"),
            ("RSTEST_PROBE", "child"),
        ],
    )?;
    assert!(
        identity.contains("release: file"),
        "the force override must make the file's value reach the probe: {identity}"
    );
    Ok(())
}

#[test]
fn an_upper_cased_field_override_does_not_reach_the_probe() -> io::Result<()> {
    // Cargo ignores the upper-cased spelling, so the child's value reaches the
    // compiler. Recording the file's value here would name an identity no
    // build runs.
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let compiler = environment_compiler(&root)?;
    write_config_file(
        &root,
        "[env]\nRSTEST_PROBE = { value = \"file\", force = false }\n",
    )?;

    let identity = identity_with_vars(
        &root,
        &root,
        &compiler,
        &[
            ("CARGO_ENV_RSTEST_PROBE_FORCE", "true"),
            ("RSTEST_PROBE", "child"),
        ],
    )?;
    assert!(
        identity.contains("release: child"),
        "an upper-cased field override must not change the probed identity: {identity}"
    );
    Ok(())
}
