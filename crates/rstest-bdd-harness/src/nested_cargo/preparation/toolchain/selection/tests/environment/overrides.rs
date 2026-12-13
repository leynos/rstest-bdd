//! Cargo's typed `CARGO_ENV_<KEY>` overrides of the `[env]` table.
//!
//! Cargo reads a whole-entry override before it reads an entry's fields, and
//! each option field through its own typed configuration key. These cases pin
//! the names, the precedence and the refusals, so the probe applies the same
//! values Cargo applies to `rustc -vV`.

use std::{ffi::OsStr, io};

use super::{
    super::{environment as filtered_environment, select, write_config},
    checkout,
    selected_environment,
    value_of,
};

#[test]
fn a_typed_override_keeps_the_map_keys_spelling() -> io::Result<()> {
    // Cargo builds an `[env]` entry's variable name from its map key with
    // `push_sensitive`, so a mixed-case key is overridden by a variable with
    // the same spelling. Upper-casing would read a variable Cargo ignores and
    // record the file's value while the build uses the override.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nprobe_mode = \"file\"\n")?;

    let respected =
        selected_environment(&root, &[("CARGO_ENV_probe_mode", OsStr::new("respected"))])?;
    assert_eq!(
        value_of(&respected, "probe_mode"),
        Some(OsStr::new("respected")),
        "the override must use the key's spelling, not an upper-cased one"
    );

    let ignored = selected_environment(&root, &[("CARGO_ENV_PROBE_MODE", OsStr::new("ignored"))])?;
    assert_eq!(
        value_of(&ignored, "probe_mode"),
        Some(OsStr::new("file")),
        "an upper-cased variable must not override a mixed-case key"
    );
    Ok(())
}

#[test]
fn a_field_override_supplies_an_existing_tables_value() -> io::Result<()> {
    // Cargo reads each option field through its typed configuration key with
    // the fixed field name upper-cased, so `_VALUE` supplies the entry's value
    // when the table only sets `force`.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { force = true }\n",
    )?;

    let pairs = selected_environment(
        &root,
        &[
            ("CARGO_ENV_RSTEST_PROBE_VALUE", OsStr::new("override")),
            ("RSTEST_PROBE", OsStr::new("child")),
        ],
    )?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("override")),
        "a field override must supply the value while the file's force applies"
    );
    Ok(())
}

#[test]
fn a_field_override_supplies_force() -> io::Result<()> {
    // The file's options table leaves `force` at its default; the environment
    // can set the field, so the child's value is overridden even though the
    // file did not ask. A plain-string entry has no fields for Cargo to read,
    // so the file must use the table form.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"file\" }\n",
    )?;

    let pairs = selected_environment(
        &root,
        &[
            ("CARGO_ENV_RSTEST_PROBE_FORCE", OsStr::new("true")),
            ("RSTEST_PROBE", OsStr::new("child")),
        ],
    )?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("file")),
        "a force override must make the file's value win over the child's"
    );
    Ok(())
}

#[test]
fn a_whole_entry_override_replaces_an_incomplete_table() -> io::Result<()> {
    // A table without `value` is invalid on its own, but Cargo's deserializer
    // reads the whole-entry override before the entry's fields, so the table
    // is replaced rather than refused.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { force = true }\n",
    )?;

    let pairs = selected_environment(&root, &[("CARGO_ENV_RSTEST_PROBE", OsStr::new("override"))])?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("override")),
        "the override must replace an options table missing its value"
    );
    Ok(())
}

#[test]
fn a_boolean_field_override_is_an_error() -> io::Result<()> {
    // Cargo reads a `force` override as a boolean and fails on anything else,
    // rather than falling back to the file's field.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"file\" }\n",
    )?;
    let environment = filtered_environment(&[("CARGO_ENV_RSTEST_PROBE_FORCE", OsStr::new("yes"))])?;

    let error =
        select(&environment, &root).expect_err("Cargo cannot read `yes` as a boolean force field");
    let text = error.to_string();
    assert!(
        text.contains("CARGO_ENV_RSTEST_PROBE_FORCE") && text.contains("true"),
        "the refusal must name the field override, got: {text}"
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
