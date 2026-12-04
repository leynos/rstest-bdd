//! Environment policy for the CLI fixture's child process.
//!
//! Every smoke test spawns `cargo bdd` through the map these tests build, so
//! the map decides which inherited variables can reach the binary. Two rules
//! matter and neither is visible from a passing smoke test: a caller-provided
//! `CARGO_TARGET_DIR` must survive so nested builds reuse the workspace's
//! compiled units, and any inherited `CARGO_BDD_*` variable must be dropped
//! because the binary reads that prefix as a configuration tier.

use std::{
    ffi::{OsStr, OsString},
    io,
};

use super::{cli_child_environment, discovery, workspace_root};

/// The child keeps a caller target directory and otherwise uses the workspace.
#[rstest::rstest]
#[case::workspace_cache(None)]
#[case::caller_cache(Some("custom-coverage-target"))]
fn cli_child_environment_reuses_target(#[case] target: Option<&str>) -> io::Result<()> {
    let vars = target
        .map(|value| vec![(OsString::from("CARGO_TARGET_DIR"), OsString::from(value))])
        .unwrap_or_default();
    let child = cli_child_environment(vars)?;
    // A caller's value is preserved as a *directory*, not necessarily as the
    // exact string: a relative value names a different place to a child that
    // runs in the fixture directory, so the helper resolves it against this
    // process's working directory before handing it over. The workspace
    // fallback is already absolute.
    let expected = target.map_or_else(
        || workspace_root().join("target"),
        |value| std::env::current_dir().expect("current dir").join(value),
    );
    assert_eq!(child.get("CARGO_TARGET_DIR"), Some(expected.as_os_str()));
    assert_eq!(
        child
            .target_directory()
            .expect("a resolved environment should yield its target directory")
            .as_deref(),
        Some(expected.as_path()),
        "the resolved target directory must be the absolute one the child receives"
    );
    Ok(())
}

/// The child cannot see a host configuration file through a discovery root.
///
/// Discovery merges `$HOME/.cargo_bdd.toml`, the XDG bases and, on Windows,
/// the home dotfile. A root left inherited is enough for a developer's own
/// file to change a smoke test's output; measured with a `HOME` dotfile
/// setting `cmds.skipped.json = true`, a listing test fails. Each root must
/// therefore name a directory that exists and holds nothing discovery looks
/// for, and `XDG_CONFIG_DIRS` must be set rather than absent because absent
/// means `/etc/xdg`.
///
/// `USERPROFILE` is deliberately absent from this list: `HOME` already
/// outranks it in the discovery order, and redirecting it makes the Windows
/// profile unresolvable, which breaks the `sccache` compiler wrapper that CI
/// installs. See `cli_child_environment_keeps_userprofile_inherited`.
#[cfg(unix)]
#[test]
fn cli_child_environment_redirects_every_discovery_root() -> io::Result<()> {
    let child = cli_child_environment(Vec::new())?;

    let mut roots = Vec::new();
    for variable in ["HOME", "XDG_CONFIG_HOME", "XDG_CONFIG_DIRS"] {
        let Some(value) = child.get(variable) else {
            panic!("{variable} must be redirected, not inherited");
        };
        let path = std::path::Path::new(value);
        assert!(path.is_dir(), "{variable} must name an existing directory");
        roots.push(path.to_path_buf());
    }

    for path in &roots {
        let entries = std::fs::read_dir(path).expect("the redirected root should be readable");
        assert_eq!(
            entries.count(),
            0,
            "{} must stay empty so no configuration can be discovered",
            path.display()
        );
    }
    let distinct: std::collections::HashSet<_> = roots.iter().collect();
    assert_eq!(
        distinct.len(),
        roots.len(),
        "each root must name its own directory, or one redirect would shadow another"
    );
    Ok(())
}

/// `USERPROFILE` is carried through untouched, never redirected.
///
/// Redirecting it looks like a harmless extension of the home redirect, and it
/// passed every local gate on Linux. On Windows it removes the only thing the
/// Known Folder API can resolve a profile from, so `directories::ProjectDirs`
/// returns `None`, and `sccache` — CI installs it as `RUSTC_WRAPPER` — panics
/// with "Unable to get config directory" on every nested cargo invocation.
/// Both Windows CI jobs went red on a tree whose Linux gates were green.
///
/// The redirect is also unnecessary: discovery consults `HOME` before
/// `USERPROFILE` on non-Unix platforms, so redirecting `HOME` already keeps a
/// developer's home dotfile out of the child.
///
/// The assertion is written so a caller-supplied value survives too, because
/// that is what the helper contract says: it adds redirections, it does not
/// overwrite the caller's intent.
#[test]
fn cli_child_environment_keeps_userprofile_inherited() -> io::Result<()> {
    let ambient = OsString::from("/home/carried-through");
    let child = cli_child_environment(vec![(OsString::from("USERPROFILE"), ambient.clone())])?;

    assert_eq!(child.get("USERPROFILE"), Some(ambient.as_os_str()));
    Ok(())
}

/// Redirection keeps the nested build's registry and toolchain resolvable.
///
/// Cargo derives `CARGO_HOME` and `RUSTUP_HOME` from the home directory this
/// policy overrides, so both must still be present and must still name the
/// ambient locations rather than the empty directory.
///
/// The expected value is worked out independently of the helper rather than
/// assumed to end in `.cargo` or `.rustup`: an explicit `CARGO_HOME` or
/// `RUSTUP_HOME` wins over the home-derived default and may name any path, so
/// asserting the default's last component would fail on a machine that sets
/// one. This machine sets neither, so the default branch is the one exercised
/// here; the explicit branch is covered by
/// `cli_child_environment_carries_an_explicit_cargo_home` below.
#[test]
fn cli_child_environment_keeps_cargo_homes_out_of_the_redirect() -> io::Result<()> {
    let child = cli_child_environment(Vec::new())?;
    let home = child.get("HOME").expect("HOME is redirected");

    for (variable, directory) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        // `let … else` rather than `.expect(...)`, because the fixed message
        // an `expect` carries cannot name which of the two variables failed.
        let Some(value) = child.get(variable) else {
            panic!("{variable} must be carried into the child");
        };
        let path = std::path::Path::new(value);
        assert!(
            !path.starts_with(std::path::Path::new(home)),
            "{variable} must not point inside the empty redirect directory"
        );
        let expected = ambient_location(variable, directory);
        assert_eq!(
            path,
            expected.as_path(),
            "{variable} must name the ambient location, not a derived one"
        );
    }
    Ok(())
}

/// An explicit `CARGO_HOME` survives the redirect unchanged.
///
/// The helper prefers a variable the developer already set over the
/// user-home default, which is what makes a custom registry cache usable at
/// all. Asserting only the default's shape would let a rewrite of the explicit
/// value pass unnoticed.
#[test]
fn cli_child_environment_carries_an_explicit_cargo_home() -> io::Result<()> {
    let custom = OsStr::new("/opt/cargo-cache");
    let child = cli_child_environment(vec![(OsString::from("CARGO_HOME"), custom.to_owned())])?;

    assert_eq!(child.get("CARGO_HOME"), Some(custom));
    Ok(())
}

/// The ambient value a Cargo home variable should carry into the child.
///
/// Mirrors the helper's precedence deliberately: an explicit variable wins,
/// otherwise the location is derived under the toolchain home Cargo itself
/// would use. That is `USERPROFILE` on Windows and `HOME` elsewhere, because
/// Cargo resolves it through the `home` crate. The rule lives in
/// [`discovery::toolchain_home`] rather than here, so this mirror cannot drift
/// from the helper it is checking.
///
/// Without an ambient toolchain home the child would carry no override at all,
/// so the empty base below yields a path that cannot equal one.
fn ambient_location(variable: &str, directory: &str) -> std::path::PathBuf {
    if let Some(explicit) = std::env::var_os(variable) {
        return std::path::PathBuf::from(explicit);
    }
    let home = discovery::toolchain_home().unwrap_or_default();
    std::path::Path::new(&home).join(directory)
}

/// A developer's own `CARGO_BDD_*` export never reaches the child.
///
/// Without the filter the child would merge that value over the file a case is
/// testing, so the file-tier assertions could pass or fail for the wrong
/// reason. Both a real setting name and an unrelated name in the same prefix
/// are checked, because the binary reads the whole prefix as configuration.
#[test]
fn cli_child_environment_drops_inherited_configuration_variables() -> io::Result<()> {
    let vars = vec![
        (
            OsString::from("CARGO_BDD_CMDS_STEPS_SKIPPED"),
            OsString::from("true"),
        ),
        (OsString::from("CARGO_BDD_LOG"), OsString::from("info")),
        (
            OsString::from("CARGO_TARGET_DIR"),
            OsString::from("kept-target"),
        ),
    ];

    let child = cli_child_environment(vars)?;

    assert_eq!(child.get("CARGO_BDD_CMDS_STEPS_SKIPPED"), None);
    assert_eq!(child.get("CARGO_BDD_LOG"), None);
    // The surviving value is resolved against this process's directory, which
    // is why the assertion compares a path rather than the literal string.
    let expected_target = std::env::current_dir()
        .expect("current dir")
        .join("kept-target");
    assert_eq!(
        child.get("CARGO_TARGET_DIR"),
        Some(expected_target.as_os_str())
    );
    assert_eq!(
        child
            .target_directory()
            .expect("a resolved environment should yield its target directory")
            .as_deref(),
        Some(expected_target.as_path())
    );
    Ok(())
}

/// Windows resolves a differently-spelled configuration name, so drop it too.
///
/// Variable names on Windows are case-insensitive but keep the spelling they
/// were set with, and `std::env::vars_os` returns that spelling. The binary
/// looks `CARGO_BDD_LOG` up literally and the operating system resolves an
/// inherited `cargo_bdd_log` to it, so an exact-case filter would forward a
/// setting the binary genuinely reads and an inherited mixed-case logging
/// export could change smoke-test output on stderr.
///
/// This is `cfg(windows)` because the requirement is Windows' alone: on a
/// case-sensitive platform the two names are different variables and dropping
/// the lowercase one would be wrong. The shared case above cannot carry the
/// assertion for that reason, so the drop is asserted here instead of being
/// left to the Windows lane to notice on its own.
#[cfg(windows)]
#[test]
fn cli_child_environment_drops_a_differently_spelled_configuration_variable() -> io::Result<()> {
    let child = cli_child_environment(vec![(
        OsString::from("cargo_bdd_log"),
        OsString::from("debug"),
    )])?;

    assert_eq!(child.get("cargo_bdd_log"), None);
    Ok(())
}

/// The configuration filter leaves a name that is merely similar alone.
///
/// The prefix test is case-insensitive on Windows, so it must not also ignore
/// the boundary. `CARGO_BDD` without the trailing underscore, and a name
/// sharing only the `CARGO_BDD` stem, are not configuration variables the
/// binary reads and have to survive. Without this case the comparison could
/// widen to the whole stem and the drop test would not notice.
#[test]
fn cli_child_environment_keeps_names_that_do_not_carry_the_prefix() -> io::Result<()> {
    let kept = ["CARGO_BDD", "CARGO_BDX_LOG", "cargo_bddx_log"];
    let vars: Vec<(OsString, OsString)> = kept
        .iter()
        .map(|name| (OsString::from(name), OsString::from("kept")))
        .collect();

    let child = cli_child_environment(vars)?;

    for name in kept {
        assert_eq!(
            child.get(name),
            Some(OsStr::new("kept")),
            "`{name}` carries no `CARGO_BDD_` prefix and must survive the filter",
        );
    }
    Ok(())
}

/// The child always runs offline, whatever the caller inherited.
///
/// The nested `cargo` behind the CLI would otherwise reach the registry on a
/// cold cache, which makes a test run depend on the network for no benefit:
/// the fixture's own graph is fetched by the Nextest setup scripts. The
/// injected value is pushed last, so even an inherited `false` cannot win.
#[rstest::rstest]
#[case::absent(None)]
#[case::false_value(Some("false"))]
#[case::empty(Some(""))]
#[case::true_value(Some("true"))]
fn cli_child_environment_forces_offline_mode(#[case] inherited: Option<&str>) -> io::Result<()> {
    let vars: Vec<(OsString, OsString)> = inherited
        .map(|value| vec![(OsString::from("CARGO_NET_OFFLINE"), OsString::from(value))])
        .unwrap_or_default();

    let child = cli_child_environment(vars)?;

    assert_eq!(
        child.get("CARGO_NET_OFFLINE"),
        Some(OsStr::new("true")),
        "the CLI's nested Cargo must run offline whatever the caller inherited"
    );
    Ok(())
}

/// A mixed-case inherited name cannot override the enforced offline setting.
///
/// Windows environment names are case-insensitive, so `cargo_net_offline` and
/// `CARGO_NET_OFFLINE` name one variable there. The environment map is keyed by
/// the exact `OsString`, so without the case-insensitive removal the lower-case
/// entry would survive as a second key and be applied after the enforced one.
#[test]
fn a_mixed_case_offline_name_cannot_override_the_default() -> io::Result<()> {
    let vars = vec![(OsString::from("cargo_net_offline"), OsString::from("false"))];

    let child = cli_child_environment(vars)?;

    assert_eq!(
        child.get("CARGO_NET_OFFLINE"),
        Some(OsStr::new("true")),
        "the enforced offline value must be the one the child reads"
    );
    if cfg!(windows) {
        assert_eq!(
            child.get("cargo_net_offline"),
            None,
            "Windows treats the names as one variable, so the inherited entry \
             must be removed rather than left to win on application order"
        );
    }
    Ok(())
}
