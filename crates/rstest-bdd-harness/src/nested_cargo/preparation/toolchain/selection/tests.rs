//! Which compiler each selector resolves to, and how a bad configuration fails.
//!
//! These cases are filesystem-only and run on every platform: they build the
//! configuration tree under a temporary directory and ask [`compiler_program`]
//! what it would probe. No compiler is spawned, so the rules about *where* each
//! selector points are stated directly rather than through a shim. The
//! behaviour that a changed compiler changes the recorded identity is covered
//! by the Unix cases in [`super::super::tests`], which run the real probe.

use std::{
    ffi::{OsStr, OsString},
    fs,
    io,
    path::{Path, PathBuf},
};

use super::{compiler_program, select};
use crate::nested_cargo::{NestedCargoEnv, ProfileDestination, env_from_vars};

/// A unique path below a fresh temporary directory.
///
/// The directory itself is removed when the returned path is built; the cases
/// only need a name that no other case shares. A fixed temporary path would let
/// two cases that run in parallel read each other's Cargo home or target, which
/// the isolation requirement forbids.
fn unique_temp_path(name: &str) -> io::Result<PathBuf> {
    Ok(tempfile::tempdir()?.path().join(name))
}

/// A filtered environment containing exactly `vars`, plus an isolated home.
///
/// The children here never build, so the target directory is synthetic but
/// absolute: [`env_from_vars`] requires one, and a relative value would be
/// resolved against whatever directory the test process happens to have.
///
/// A unique `CARGO_HOME` is supplied unless the case names one. The resolver
/// refuses an environment that names no home, because Cargo's own default would
/// come from the child's account entry; the isolated home also keeps the host's
/// real Cargo configuration out of every case.
fn environment(vars: &[(&str, &OsStr)]) -> io::Result<NestedCargoEnv> {
    let mut pairs: Vec<(OsString, OsString)> = vars
        .iter()
        .map(|(key, value)| (OsString::from(*key), value.to_os_string()))
        .collect();
    if !pairs
        .iter()
        .any(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case("CARGO_HOME"))
    {
        pairs.push((
            OsString::from("CARGO_HOME"),
            unique_temp_path("cargo-home")?.into_os_string(),
        ));
    }
    let target = unique_temp_path("target")?;
    env_from_vars(pairs, Some(&target), ProfileDestination::Caller)
}

/// Write `contents` to `<directory>/.cargo/<entry>`.
fn write_config(directory: &Path, entry: &str, contents: &str) -> io::Result<()> {
    let cargo = directory.join(".cargo");
    fs::create_dir_all(&cargo)?;
    fs::write(cargo.join(entry), contents)
}

/// A temporary checkout whose resolved root is the anchor of its configuration.
///
/// The root is canonicalized because the discovery walk reports configuration
/// through the resolved prefix, so a raw temporary path would never equal the
/// path the resolver used.
fn checkout() -> io::Result<(tempfile::TempDir, PathBuf)> {
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    Ok((directory, root))
}

#[test]
fn rustc_wins_over_every_other_selector() -> io::Result<()> {
    // Cargo's own precedence: the direct override beats the config-form
    // variable, which beats a configuration file. A resolver that read the
    // configuration first would identify a compiler the build never runs.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = \"from-config\"\n")?;
    let environment = environment(&[
        ("RUSTC", OsStr::new("from-rustc")),
        ("CARGO_BUILD_RUSTC", OsStr::new("from-build")),
    ])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("from-rustc"),
        "RUSTC must beat CARGO_BUILD_RUSTC and the configuration file"
    );
    Ok(())
}

#[test]
fn cargo_build_rustc_wins_over_a_configuration_file() -> io::Result<()> {
    // `CARGO_BUILD_RUSTC` is the environment form of `build.rustc`, and Cargo
    // gives environment values precedence over configuration files.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = \"from-config\"\n")?;
    let environment = environment(&[("CARGO_BUILD_RUSTC", OsStr::new("from-build"))])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("from-build"),
        "CARGO_BUILD_RUSTC must beat a build.rustc configuration value"
    );
    Ok(())
}

#[test]
fn a_configuration_file_selects_the_compiler_without_an_environment_value() -> io::Result<()> {
    // The third mechanism: with no environment override, the compiler comes
    // from the configuration Cargo reads, not from the one beside Cargo.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = \"from-config\"\n")?;
    let environment = environment(&[])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("from-config"),
        "a build.rustc value must select the compiler when no variable does"
    );
    Ok(())
}

#[test]
fn a_relative_configuration_value_is_anchored_to_the_project_root() -> io::Result<()> {
    // Cargo resolves a path in `.cargo/config.toml` against the directory
    // *above* `.cargo`, not against the nested build's directory. Resolving it
    // against the working directory would read `<nested>/tools/rustc`, and
    // against the file's own directory would read `<root>/.cargo/tools/rustc`;
    // both are paths the build never runs.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = \"tools/rustc\"\n")?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;
    let environment = environment(&[])?;

    assert_eq!(
        compiler_program(&environment, &nested)?,
        root.join("tools/rustc"),
        "a configuration-relative compiler belongs to the configuration's anchor"
    );
    Ok(())
}

#[test]
fn the_nearest_configuration_file_wins() -> io::Result<()> {
    // Cargo merges configuration by proximity: a value in a nearer file beats
    // the same key in an ancestor. Reading the ancestor's compiler would name
    // one the nested build never runs.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = \"root-compiler\"\n")?;
    write_config(
        &root.join("nested"),
        "config.toml",
        "[build]\nrustc = \"near-compiler\"\n",
    )?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;
    let environment = environment(&[])?;

    assert_eq!(
        compiler_program(&environment, &nested)?,
        PathBuf::from("near-compiler"),
        "the configuration nearest the nested build must win"
    );
    Ok(())
}

#[test]
fn the_legacy_configuration_name_wins_when_both_exist() -> io::Result<()> {
    // Cargo documents that when both accepted names exist it reads the file
    // without the extension. Reading the ignored `config.toml` instead would
    // identify a compiler the build never runs — and the fingerprint would then
    // miss an in-place replacement at the path the build does use.
    let (_directory, root) = checkout()?;
    write_config(&root, "config", "[build]\nrustc = \"legacy\"\n")?;
    write_config(&root, "config.toml", "[build]\nrustc = \"modern\"\n")?;
    let environment = environment(&[])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("legacy"),
        "the extensionless configuration Cargo reads must be the one consulted"
    );
    Ok(())
}

#[test]
fn the_cargo_home_configuration_is_read_from_the_child_environment() -> io::Result<()> {
    // The nested build may redirect `CARGO_HOME`; the configuration there is
    // then part of what it reads. Consulting this process's variable instead
    // would identify the compiler of a different Cargo home.
    let (_directory, root) = checkout()?;
    let cargo_home = tempfile::tempdir()?;
    fs::write(
        cargo_home.path().join("config.toml"),
        "[build]\nrustc = \"home-compiler\"\n",
    )?;
    let environment = environment(&[("CARGO_HOME", cargo_home.path().as_os_str())])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("home-compiler"),
        "the child's CARGO_HOME configuration must select the compiler"
    );
    Ok(())
}

#[test]
fn an_unrelated_configuration_does_not_change_the_selection() -> io::Result<()> {
    // A configuration without `build.rustc` must fall through to the same
    // compiler the absence of configuration selects. Treating "no key" as an
    // empty compiler would make every unrelated configuration break every
    // preparation.
    let (_directory, root) = checkout()?;
    let environment = environment(&[])?;
    let without = compiler_program(&environment, &root)?;

    write_config(&root, "config.toml", "[profile.dev]\nincremental = false\n")?;
    let with = compiler_program(&environment, &root)?;

    assert_eq!(
        with, without,
        "a configuration without build.rustc must not select a compiler"
    );
    Ok(())
}

#[test]
fn a_configuration_value_that_is_not_a_string_is_an_error() -> io::Result<()> {
    // Cargo refuses a non-string `build.rustc` rather than ignoring it. Falling
    // through here would identify the sibling compiler while the build fails —
    // or, worse, runs one selected elsewhere — so the probe reports instead.
    let (_directory, root) = checkout()?;
    let config = root.join(".cargo/config.toml");
    write_config(&root, "config.toml", "[build]\nrustc = 3\n")?;
    let environment = environment(&[])?;

    let error = compiler_program(&environment, &root)
        .expect_err("a non-string build.rustc must not be ignored");
    let text = error.to_string();
    let path = config.display().to_string();
    assert!(
        text.contains("must be a string") && text.contains(&path),
        "the refusal must name the key and the file, got: {text}"
    );
    Ok(())
}

#[test]
fn a_malformed_configuration_file_is_an_error() -> io::Result<()> {
    // The build would refuse a file Cargo cannot parse, so a silent fallback to
    // another compiler would describe a toolchain the build never uses.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build\n")?;
    let environment = environment(&[])?;

    let error =
        compiler_program(&environment, &root).expect_err("a malformed configuration must refuse");
    assert!(
        error
            .to_string()
            .contains("cannot parse Cargo configuration"),
        "the refusal must name the parse failure, got: {error}"
    );
    Ok(())
}

#[test]
fn a_dotted_build_rustc_key_is_read_like_a_table_value() -> io::Result<()> {
    // TOML writes the same key as `[build] rustc = "…"` or `build.rustc = "…"`,
    // and Cargo accepts both. A reader that matched the section spelling only
    // would miss the dotted form and identify the sibling compiler.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "build.rustc = \"dotted\"\n")?;
    let environment = environment(&[])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("dotted"),
        "the dotted spelling must select the same compiler as the table"
    );
    Ok(())
}

#[test]
fn a_malformed_configuration_is_reported_even_when_rustc_selects() -> io::Result<()> {
    // Cargo loads its configuration hierarchy before it resolves the compiler,
    // so a malformed applicable file fails the build even when `RUSTC` names
    // the compiler. Returning early on the selector would let the probe record
    // an identity for a build that cannot start.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build\n")?;
    let environment = environment(&[("RUSTC", OsStr::new("from-rustc"))])?;

    let error = compiler_program(&environment, &root)
        .expect_err("a malformed configuration must refuse even with RUSTC set");
    assert!(
        error
            .to_string()
            .contains("cannot parse Cargo configuration"),
        "the refusal must name the parse failure, got: {error}"
    );
    Ok(())
}

#[test]
fn a_malformed_ancestor_is_reported_after_a_nearer_file_selects() -> io::Result<()> {
    // The nearest file wins the key, but Cargo still reads every ancestor, so
    // a malformed one fails the build. Stopping at the first match would hide
    // that failure and record a compiler the build never runs.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build\n")?;
    write_config(
        &root.join("nested"),
        "config.toml",
        "[build]\nrustc = \"near-compiler\"\n",
    )?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;
    let environment = environment(&[])?;

    let error = compiler_program(&environment, &nested)
        .expect_err("a malformed ancestor must refuse after a nearer file selects");
    assert!(
        error
            .to_string()
            .contains("cannot parse Cargo configuration"),
        "the refusal must name the parse failure, got: {error}"
    );
    Ok(())
}

#[test]
fn a_backslash_only_cargo_build_rustc_follows_cargos_platform_rule() -> io::Result<()> {
    // The environment form of `build.rustc` uses Cargo's `string_to_path` rule,
    // where `\` is a separator only on Windows. Treating it as one on Unix
    // would join a value Cargo looks up on `PATH`.
    let (_directory, root) = checkout()?;
    let environment = environment(&[("CARGO_BUILD_RUSTC", OsStr::new("tools\\rustc"))])?;
    let selected = compiler_program(&environment, &root)?;

    if cfg!(windows) {
        assert_eq!(
            selected,
            root.join("tools\\rustc"),
            "a Windows configuration value containing a backslash is relative"
        );
    } else {
        assert_eq!(
            selected,
            PathBuf::from("tools\\rustc"),
            "a Unix configuration value with no slash is a bare name"
        );
    }
    Ok(())
}

#[test]
fn a_backslash_only_build_rustc_file_follows_cargos_platform_rule() -> io::Result<()> {
    // A TOML literal string keeps the backslash single.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "build.rustc = 'tools\\rustc'\n")?;
    let environment = environment(&[])?;
    let selected = compiler_program(&environment, &root)?;

    if cfg!(windows) {
        assert_eq!(
            selected,
            root.join("tools\\rustc"),
            "a Windows configuration value containing a backslash is relative"
        );
    } else {
        assert_eq!(
            selected,
            PathBuf::from("tools\\rustc"),
            "a Unix configuration value with no slash is a bare name"
        );
    }
    Ok(())
}

mod environment;
#[cfg(unix)]
mod platform;
#[cfg(windows)]
mod windows;

#[test]
fn a_farther_non_string_build_rustc_is_not_an_error_when_the_nearer_wins() -> io::Result<()> {
    // Cargo merges the hierarchy before it reads the key, so only the winning
    // `build.rustc` is type-checked. Verified against Cargo 1.88: a nearer
    // string over a farther boolean loads, and the build proceeds to the
    // compiler probe. Checking every file's type would refuse a configuration
    // Cargo accepts.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = false\n")?;
    write_config(
        &root.join("near"),
        "config.toml",
        "[build]\nrustc = \"near-rustc\"\n",
    )?;
    let near = root.join("near");
    fs::create_dir_all(near.join("deeper"))?;
    let environment = environment(&[])?;

    let selected = compiler_program(&environment, &near.join("deeper"))?;
    assert_eq!(
        selected,
        PathBuf::from("near-rustc"),
        "the nearer string must be selected without rejecting the farther boolean"
    );
    Ok(())
}

#[test]
fn a_winning_non_string_build_rustc_is_an_error() -> io::Result<()> {
    // The reverse case must still refuse: this is the value Cargo reads.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = false\n")?;
    let environment = environment(&[])?;

    let error = compiler_program(&environment, &root)
        .expect_err("the winning build.rustc must be a string");
    assert!(
        error.to_string().contains("build.rustc"),
        "the refusal must name the key, got: {error}"
    );
    Ok(())
}

#[cfg(not(windows))]
#[test]
fn an_omitted_home_refuses_when_this_process_has_one() -> io::Result<()> {
    // The child's omitted home cannot be reproduced from a parent home: on
    // Unix the two may be different accounts. Driving the seam directly keeps
    // the branch reachable without touching the ambient environment.
    let (_directory, root) = checkout()?;
    let environment = env_from_vars(
        vec![],
        Some(&unique_temp_path("target")?),
        ProfileDestination::Caller,
    )?;

    let error = super::config::child_cargo_home_with(&environment, &root, || {
        Some(super::config::ParentHome::Named)
    })
    .expect_err("a parent home the child does not receive must refuse");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal must report the missing home variables: {error}"
    );
    Ok(())
}

#[cfg(not(windows))]
#[test]
fn an_omitted_home_resolves_the_account_entry_when_this_process_has_none() -> io::Result<()> {
    // Only the account-entry branch may resolve: it is the home the child's
    // own passwd entry would supply.
    let (_directory, root) = checkout()?;
    let environment = env_from_vars(
        vec![],
        Some(&unique_temp_path("target")?),
        ProfileDestination::Caller,
    )?;

    let resolved = super::config::child_cargo_home_with(&environment, &root, || {
        Some(super::config::ParentHome::Account(PathBuf::from(
            "/account/home",
        )))
    })?;
    assert_eq!(
        resolved,
        Some(PathBuf::from("/account/home/.cargo")),
        "the account-entry branch must supply the Cargo home"
    );
    Ok(())
}
