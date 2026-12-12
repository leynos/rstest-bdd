//! Cargo's `[env]` configuration as an input to the compiler probe.
//!
//! Cargo applies the merged `[env]` table to the `rustc -vV` invocation it
//! fingerprints. These cases pin the merge rules the probe implements: nearer
//! files win, `force` decides whether a child value is overridden, `relative`
//! anchors at the configuration's directory, and Cargo's refused keys are
//! errors rather than silently ignored values.

use std::{
    ffi::{OsStr, OsString},
    fs,
    io,
    path::Path,
};

use super::{super::select, checkout, environment as filtered_environment, write_config};

/// The extra environment `select` resolves at `root`.
fn selected_environment(
    root: &Path,
    vars: &[(&str, &OsStr)],
) -> io::Result<Vec<(OsString, OsString)>> {
    let environment = filtered_environment(vars)?;
    Ok(select(&environment, root)?.environment)
}

/// The value of `key` in a selected environment, if it was applied.
fn value_of<'a>(pairs: &'a [(OsString, OsString)], key: &str) -> Option<&'a OsStr> {
    pairs
        .iter()
        .find(|(name, _)| name.as_os_str() == OsStr::new(key))
        .map(|(_, value)| value.as_os_str())
}

#[test]
fn a_simple_env_value_is_applied() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nRSTEST_PROBE = \"one\"\n")?;

    let pairs = selected_environment(&root, &[])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("one")),
        "a simple [env] value must reach the probe"
    );
    Ok(())
}

#[test]
fn a_forced_env_value_overrides_the_child() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"one\", force = true }\n",
    )?;

    let pairs = selected_environment(&root, &[("RSTEST_PROBE", OsStr::new("child"))])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("one")),
        "force = true must override the child's value"
    );
    Ok(())
}

#[test]
fn an_unforced_env_value_yields_to_the_child() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nRSTEST_PROBE = \"one\"\n")?;

    let pairs = selected_environment(&root, &[("RSTEST_PROBE", OsStr::new("child"))])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        None,
        "a value without force must leave the child's environment alone"
    );
    Ok(())
}

#[test]
fn a_relative_env_value_is_anchored_to_the_configuration() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"tools\", relative = true }\n",
    )?;

    let pairs = selected_environment(&root, &[])?;
    let expected = root.join("tools");
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(expected.as_os_str()),
        "relative = true must anchor at the configuration's directory"
    );
    Ok(())
}

#[test]
fn the_nearest_env_value_wins() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nRSTEST_PROBE = \"far\"\n")?;
    write_config(
        &root.join("nested"),
        "config.toml",
        "[env]\nRSTEST_PROBE = \"near\"\n",
    )?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;
    let environment = filtered_environment(&[])?;

    let selected = select(&environment, &nested)?;
    assert_eq!(
        value_of(&selected.environment, "RSTEST_PROBE"),
        Some(OsStr::new("near")),
        "the configuration nearest the nested build must win"
    );
    Ok(())
}

#[test]
fn a_disallowed_env_key_is_an_error() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRUSTUP_TOOLCHAIN = \"pinned\"\n",
    )?;
    let environment = filtered_environment(&[])?;

    let error = select(&environment, &root)
        .expect_err("Cargo refuses RUSTUP_TOOLCHAIN in [env], so the probe must too");
    let text = error.to_string();
    assert!(
        text.contains("RUSTUP_TOOLCHAIN") && text.contains("not supported"),
        "the refusal must name the refused key, got: {text}"
    );
    Ok(())
}

#[test]
fn a_malformed_env_value_is_an_error() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nRSTEST_PROBE = 3\n")?;
    let environment = filtered_environment(&[])?;

    let error = select(&environment, &root)
        .expect_err("a value that is neither a string nor a table must refuse");
    assert!(
        error.to_string().contains("string or table"),
        "the refusal must name the accepted shapes, got: {error}"
    );
    Ok(())
}
