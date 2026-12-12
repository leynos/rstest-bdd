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

use rstest::rstest;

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

#[rstest]
#[case::forced(
    "[env]\nRSTEST_PROBE = { value = \"one\", force = true }\n",
    Some(OsStr::new("one"))
)]
#[case::unforced("[env]\nRSTEST_PROBE = \"one\"\n", None)]
fn the_force_flag_decides_whether_the_child_value_survives(
    #[case] config: &str,
    #[case] expected: Option<&OsStr>,
) -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", config)?;

    let pairs = selected_environment(&root, &[("RSTEST_PROBE", OsStr::new("child"))])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        expected,
        "force must decide whether the child's environment survives"
    );
    Ok(())
}

#[test]
fn a_typed_override_replaces_a_file_entry() -> io::Result<()> {
    // Cargo reads `CARGO_ENV_<KEY>` as a typed override of an `[env]` entry.
    // Ignoring it would identify a compiler under the file's value while the
    // build runs with the override.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nRSTEST_PROBE = \"file\"\n")?;

    let pairs = selected_environment(&root, &[("CARGO_ENV_RSTEST_PROBE", OsStr::new("override"))])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("override")),
        "a typed override must replace the file's entry"
    );
    Ok(())
}

#[test]
fn a_typed_override_discards_the_file_force() -> io::Result<()> {
    // The override becomes a plain string entry, so a file `force = true` no
    // longer applies and the child's own value survives.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"file\", force = true }\n",
    )?;

    let pairs = selected_environment(
        &root,
        &[
            ("CARGO_ENV_RSTEST_PROBE", OsStr::new("override")),
            ("RSTEST_PROBE", OsStr::new("child")),
        ],
    )?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        None,
        "an override without force must leave the child's value in place"
    );
    Ok(())
}

#[test]
fn a_boolean_override_is_an_error() -> io::Result<()> {
    // Cargo turns `true` into a boolean, which an `[env]` entry cannot hold,
    // so reading the table fails. The probe refuses rather than inventing the
    // string Cargo never uses.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nRSTEST_PROBE = \"file\"\n")?;
    let environment = filtered_environment(&[("CARGO_ENV_RSTEST_PROBE", OsStr::new("true"))])?;

    let error =
        select(&environment, &root).expect_err("Cargo cannot read a boolean as an [env] entry");
    let text = error.to_string();
    assert!(
        text.contains("CARGO_ENV_RSTEST_PROBE") && text.contains("boolean"),
        "the refusal must name the override and its type, got: {text}"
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
fn option_fields_merge_across_files() -> io::Result<()> {
    // Cargo merges configuration tables recursively before it reads an entry,
    // so a nearer `value` keeps an ancestor's `force`. Taking the nearest
    // whole entry would let the child's value win and record an environment
    // Cargo never uses.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"parent\", force = true }\n",
    )?;
    write_config(
        &root.join("nested"),
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"near\" }\n",
    )?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;

    let pairs = selected_environment(&nested, &[("RSTEST_PROBE", OsStr::new("child"))])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("near")),
        "the ancestor's force must apply to the nearer value"
    );
    Ok(())
}

#[test]
fn a_relative_option_from_an_ancestor_uses_the_nearer_entry_anchor() -> io::Result<()> {
    // The merged entry keeps the ancestor's `relative = true`; the nearer file
    // defines the entry, and Cargo anchors the merged table at that definition.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"parent\", relative = true }\n",
    )?;
    write_config(
        &root.join("nested"),
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"tools\" }\n",
    )?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;

    let pairs = selected_environment(&nested, &[])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(root.join("nested/tools").as_os_str()),
        "a relative value must resolve against the file that supplied it"
    );
    Ok(())
}

#[test]
fn a_nearer_relative_option_anchors_at_the_nearer_entry() -> io::Result<()> {
    // The nearer file sets only `relative = true`; the value comes from the
    // ancestor's table form. Cargo resolves the merged entry against the
    // nearer table's definition, so the ancestor's value is anchored at the
    // nearer root. (A nearer table cannot merge with an ancestor simple
    // string; Cargo refuses that.)
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"tools\" }\n",
    )?;
    write_config(
        &root.join("nested"),
        "config.toml",
        "[env]\nRSTEST_PROBE = { relative = true }\n",
    )?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;

    let pairs = selected_environment(&nested, &[])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(root.join("nested/tools").as_os_str()),
        "the merged entry must resolve against the nearer file's anchor"
    );
    Ok(())
}

#[test]
fn a_table_and_scalar_conflict_is_an_error() -> io::Result<()> {
    // Cargo refuses to merge a table with a scalar, so the probe must refuse
    // rather than choose one file's build to describe.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nRSTEST_PROBE = \"parent\"\n")?;
    write_config(
        &root.join("nested"),
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"near\" }\n",
    )?;
    let nested = root.join("nested/deeper");
    fs::create_dir_all(&nested)?;
    let environment = filtered_environment(&[])?;

    let error = select(&environment, &nested)
        .expect_err("Cargo refuses a table/scalar merge, so the probe must too");
    let text = error.to_string();
    assert!(
        text.contains("env.RSTEST_PROBE") && text.contains("cannot be merged"),
        "the refusal must name the conflicting key, got: {text}"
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
