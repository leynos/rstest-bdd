//! Cargo's typed `CARGO_ENV_<key>` overrides of the `[env]` table.
//!
//! Every expectation here was checked against Cargo 1.88 with a compiler shim
//! that printed the environment it received, because the deserializer's rules
//! are not obvious from the source: a whole-entry override replaces the entry
//! whatever its shape, an option-field override applies only to a field the
//! table defines, and both names keep the configuration's spelling.

use std::{ffi::OsStr, io};

use super::{
    super::{environment as filtered_environment, select, write_config},
    checkout,
    selected_environment,
    value_of,
};

/// `CARGO_ENV_RSTEST_PROBE` and `CARGO_ENV_RSTEST_PROBE_*` for one case.
fn probe_vars<'a>(pairs: &'a [(&'a str, &'a str)]) -> Vec<(&'a str, &'a OsStr)> {
    pairs
        .iter()
        .map(|(key, value)| (*key, OsStr::new(*value)))
        .collect()
}

#[test]
fn a_whole_entry_override_keeps_the_map_keys_spelling() -> io::Result<()> {
    // Cargo builds an entry's variable name from its map key through the
    // case-sensitive key form, so a mixed-case key is overridden only by the
    // same spelling. Checked against Cargo 1.88: `probe_mode` becomes
    // `override`, `PROBE_MODE` leaves `file`.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[env]\nprobe_mode = \"file\"\n")?;

    let respected =
        selected_environment(&root, &probe_vars(&[("CARGO_ENV_probe_mode", "override")]))?;
    assert_eq!(
        value_of(&respected, "probe_mode"),
        Some(OsStr::new("override")),
        "the override must use the key's spelling, not an upper-cased one"
    );

    let ignored = selected_environment(&root, &probe_vars(&[("CARGO_ENV_PROBE_MODE", "ignored")]))?;
    assert_eq!(
        value_of(&ignored, "probe_mode"),
        Some(OsStr::new("file")),
        "an upper-cased variable must not override a mixed-case key"
    );
    Ok(())
}

#[test]
fn a_whole_entry_override_replaces_an_incomplete_table() -> io::Result<()> {
    // A table without `value` is invalid on its own, but Cargo reads the
    // whole-entry override before the entry's fields. Checked against Cargo
    // 1.88: the table is replaced rather than refused.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { force = true }\n",
    )?;

    let pairs = selected_environment(
        &root,
        &probe_vars(&[("CARGO_ENV_RSTEST_PROBE", "override")]),
    )?;
    assert_eq!(
        value_of(&pairs, "RSTEST_PROBE"),
        Some(OsStr::new("override")),
        "the override must replace an options table missing its value"
    );
    Ok(())
}

#[test]
fn a_whole_entry_override_is_typed() -> io::Result<()> {
    // The whole-entry override is typed, so `true` is a boolean an `[env]`
    // entry cannot hold. Cargo 1.88 refuses to load the key; the probe refuses
    // too rather than inventing the string `"true"`.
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
fn a_defined_fields_override_uses_the_fields_spelling() -> io::Result<()> {
    // A field the table defines is read through its own lowercase key. Checked
    // against Cargo 1.88: `_force` applies the file's value over the child's,
    // while `_FORCE` is ignored and the child wins.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"file\", force = false }\n",
    )?;

    let applied = selected_environment(
        &root,
        &probe_vars(&[
            ("CARGO_ENV_RSTEST_PROBE_force", "true"),
            ("RSTEST_PROBE", "child"),
        ]),
    )?;
    assert_eq!(
        value_of(&applied, "RSTEST_PROBE"),
        Some(OsStr::new("file")),
        "the lower-case field override must make the file's value win"
    );

    let ignored = selected_environment(
        &root,
        &probe_vars(&[
            ("CARGO_ENV_RSTEST_PROBE_FORCE", "true"),
            ("RSTEST_PROBE", "child"),
        ]),
    )?;
    assert_eq!(
        value_of(&ignored, "RSTEST_PROBE"),
        None,
        "an upper-cased field override must not apply"
    );
    Ok(())
}

#[test]
fn a_field_override_supplies_the_defined_values_replacement() -> io::Result<()> {
    // `value` is untyped: `_value` replaces it with whatever string the
    // variable holds. Checked against Cargo 1.88: the compiler receives
    // `injected`, and a numeric `3` reaches it as the string `"3"`.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"file\", force = true }\n",
    )?;

    let replaced = selected_environment(
        &root,
        &probe_vars(&[("CARGO_ENV_RSTEST_PROBE_value", "injected")]),
    )?;
    assert_eq!(
        value_of(&replaced, "RSTEST_PROBE"),
        Some(OsStr::new("injected")),
        "a `_value` override must replace the table's value"
    );

    let numeric =
        selected_environment(&root, &probe_vars(&[("CARGO_ENV_RSTEST_PROBE_value", "3")]))?;
    assert_eq!(
        value_of(&numeric, "RSTEST_PROBE"),
        Some(OsStr::new("3")),
        "`value` is untyped, so a numeric override stays a string"
    );
    Ok(())
}

#[test]
fn an_omitted_field_ignores_its_override() -> io::Result<()> {
    // Cargo never asks the deserializer for a field the table omits, so no
    // spelling of its override applies. Checked against Cargo 1.88: the child
    // wins whether the override is `_force` or `_FORCE`.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"file\" }\n",
    )?;

    for name in [
        "CARGO_ENV_RSTEST_PROBE_force",
        "CARGO_ENV_RSTEST_PROBE_FORCE",
    ] {
        let pairs = selected_environment(
            &root,
            &probe_vars(&[(name, "true"), ("RSTEST_PROBE", "child")]),
        )?;
        assert_eq!(
            value_of(&pairs, "RSTEST_PROBE"),
            None,
            "an omitted field must ignore `{name}`, leaving the child's value"
        );
    }
    Ok(())
}

#[test]
fn a_field_override_does_not_supply_a_missing_value() -> io::Result<()> {
    // A table without `value` stays invalid: Cargo asks for `value` because
    // the table defines no such field, and the override cannot stand in.
    // Checked against Cargo 1.88, which refuses to load the key.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { force = true }\n",
    )?;
    let environment =
        filtered_environment(&[("CARGO_ENV_RSTEST_PROBE_value", OsStr::new("injected"))])?;

    let error = select(&environment, &root)
        .expect_err("a table without `value` is invalid even with a `_value` override");
    assert!(
        error.to_string().contains("env.RSTEST_PROBE.value"),
        "the refusal must name the missing value, got: {error}"
    );
    Ok(())
}

#[test]
fn a_malformed_defined_field_override_is_an_error() -> io::Result<()> {
    // The override of a defined field is read as that field's type, so a
    // non-boolean `force` fails however usable the file's value is. Checked
    // against Cargo 1.88, which refuses to load the key.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[env]\nRSTEST_PROBE = { value = \"file\", force = false }\n",
    )?;
    let environment = filtered_environment(&[("CARGO_ENV_RSTEST_PROBE_force", OsStr::new("yes"))])?;

    let error =
        select(&environment, &root).expect_err("Cargo cannot read `yes` as a boolean force field");
    let text = error.to_string();
    assert!(
        text.contains("CARGO_ENV_RSTEST_PROBE_force") && text.contains("true"),
        "the refusal must name the field override, got: {text}"
    );
    Ok(())
}

#[test]
fn a_malformed_file_field_is_an_error_despite_a_valid_override() -> io::Result<()> {
    // Cargo deserializes the merged table before it compares an override, so a
    // non-boolean `force` or `relative` fails the build whatever the
    // environment holds. Checked against Cargo 1.88: both fields are refused
    // with and without a valid override, and no compiler runs.
    for field in ["force", "relative"] {
        let (_directory, root) = checkout()?;
        write_config(
            &root,
            "config.toml",
            &format!("[env]\nRSTEST_PROBE = {{ value = \"file\", {field} = \"bad\" }}\n"),
        )?;
        let override_name = format!("CARGO_ENV_RSTEST_PROBE_{field}");
        let environment = filtered_environment(&[(override_name.as_str(), OsStr::new("true"))])?;

        let error = select(&environment, &root)
            .expect_err("a non-boolean file field must refuse despite a valid override");
        let text = error.to_string();
        assert!(
            text.contains(field) && text.contains("boolean"),
            "the refusal must name the malformed `{field}` field, got: {text}"
        );
    }
    Ok(())
}
