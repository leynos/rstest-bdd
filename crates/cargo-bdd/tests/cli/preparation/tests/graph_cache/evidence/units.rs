//! Selected units across several targets and dependency kinds.
//!
//! Cargo resolves every requested target and compiles a package once for the
//! target and once for the host when it is both a normal and a build
//! dependency. The closure must name the union of those units; these cases
//! remove a package selected only by the second target or the second unit kind
//! and require admission to refuse it.

use rstest::rstest;

use super::{
    super::write_raw,
    fixture_root,
    metadata_with,
    package_id,
    scratch,
    selected::metadata_with_host_dependencies,
};
use crate::preparation::graph_cache::load;
/// The fixture package whose manifest and node these cases rewrite.
const FIXTURE: &str = crate::preparation::FIXTURE_PACKAGE;

#[rstest]
fn a_target_array_requires_the_union_of_selected_packages(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The x86_64 target selects `target-dep`, while the aarch64 target selects
    // `host-only-dep`. Validating either target alone would admit a closure
    // that omits the other target's package, which is compiled all the same.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let metadata = metadata_with_host_dependencies()?;
    let targets = [
        ("x86_64-unknown-linux-gnu", &["target_arch=\"x86_64\""][..]),
        (
            "aarch64-unknown-linux-gnu",
            &["target_arch=\"aarch64\""][..],
        ),
    ];
    write_record(
        &scratch,
        &["host-dep", "target-dep", "host-only-dep"],
        &metadata,
        &targets,
    )?;
    load(root, "inputs")?.ok_or_else(|| eyre::eyre!("the complete union must be admitted"))?;

    // `host-dep` is a build dependency, so it stays selected through the host
    // cfg even when only the aarch64 target is considered; dropping
    // `host-only-dep` isolates the second target's contribution.
    write_record(&scratch, &["host-dep", "target-dep"], &metadata, &targets)?;
    let error = load(root, "inputs").expect_err("the second target's package must be required");
    assert!(
        format!("{error:#}").contains("a package the selected target resolves"),
        "the refusal must name the omitted package: {error:#}"
    );
    Ok(())
}

#[rstest]
fn both_kinds_of_a_shared_dependency_are_walked(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The fixture depends on `dual` both normally, gated to the target, and as
    // a build dependency, gated to the host. The target unit reaches
    // `target-grandchild`; the host unit reaches `host-grandchild`. A walk that
    // stopped after the first active kind would never reach the host
    // grandchild, so omitting it would pass.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let metadata = metadata_with_dual_unit_dependency()?;
    let targets = [("x86_64-unknown-linux-gnu", &["target_arch=\"x86_64\""][..])];
    write_record(
        &scratch,
        &["dual", "target-grandchild", "host-grandchild"],
        &metadata,
        &targets,
    )?;
    load(root, "inputs")?.ok_or_else(|| eyre::eyre!("both units must be admitted"))?;

    write_record(
        &scratch,
        &["dual", "target-grandchild"],
        &metadata,
        &targets,
    )?;
    let error = load(root, "inputs").expect_err("the host unit's grandchild must be required");
    assert!(
        format!("{error:#}").contains("host-grandchild"),
        "the refusal must name the package reached only by the host unit: {error:#}"
    );
    Ok(())
}

#[rstest]
fn a_targeted_path_does_not_switch_targets(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The fixture reaches `parent-holder` only on x86_64, and `parent-holder`
    // reaches `wrong-child` only on aarch64. Cargo's x86_64 tree therefore
    // stops at the holder; matching each edge against any recorded target
    // would wrongly require the child.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let metadata = metadata_with_mismatched_gates()?;
    let targets = [
        ("x86_64-unknown-linux-gnu", &["target_arch=\"x86_64\""][..]),
        (
            "aarch64-unknown-linux-gnu",
            &["target_arch=\"aarch64\""][..],
        ),
    ];
    write_record(&scratch, &["parent-holder"], &metadata, &targets)?;
    load(root, "inputs")?
        .ok_or_else(|| eyre::eyre!("a child gated to another target must not be required"))?;
    Ok(())
}

/// A metadata document whose successive edges gate different targets.
///
/// The fixture reaches `parent-holder` only on x86_64, and `parent-holder`
/// reaches `wrong-child` only on aarch64, so neither target's tree selects the
/// whole path.
fn metadata_with_mismatched_gates() -> eyre::Result<String> {
    let mut value: serde_json::Value =
        serde_json::from_str(&metadata_with(&["parent-holder", "wrong-child"]))?;
    let fixture = package_id(FIXTURE);
    let holder = package_id("parent-holder");
    if let Some(package) = packages_mut(&mut value)?
        .iter_mut()
        .find(|package| named(package, FIXTURE))
    {
        set(
            package,
            "dependencies",
            serde_json::json!([manifest_entry(
                "parent-holder",
                None,
                Some("cfg(target_arch = \"x86_64\")"),
            )]),
        );
    }
    if let Some(package) = packages_mut(&mut value)?
        .iter_mut()
        .find(|package| named(package, "parent-holder"))
    {
        set(
            package,
            "dependencies",
            serde_json::json!([manifest_entry(
                "wrong-child",
                None,
                Some("cfg(target_arch = \"aarch64\")"),
            )]),
        );
    }
    if let Some(node) = nodes_mut(&mut value)?
        .iter_mut()
        .find(|node| identified(node, &fixture))
    {
        set(
            node,
            "deps",
            serde_json::json!([{
                "name": "parent_holder",
                "pkg": holder,
                "dep_kinds": [
                    {"kind": null, "target": "cfg(target_arch = \"x86_64\")"},
                ],
            }]),
        );
    }
    if let Some(node) = nodes_mut(&mut value)?
        .iter_mut()
        .find(|node| identified(node, &holder))
    {
        set(
            node,
            "deps",
            serde_json::json!([{
                "name": "wrong_child",
                "pkg": package_id("wrong-child"),
                "dep_kinds": [
                    {"kind": null, "target": "cfg(target_arch = \"aarch64\")"},
                ],
            }]),
        );
    }
    Ok(serde_json::to_string(&value)?)
}

/// Whether a package entry is named `name`.
fn named(package: &serde_json::Value, name: &str) -> bool {
    package.get("name").and_then(serde_json::Value::as_str) == Some(name)
}

/// Whether a resolved node is for `id`.
fn identified(node: &serde_json::Value, id: &str) -> bool {
    node.get("id").and_then(serde_json::Value::as_str) == Some(id)
}

/// Write a record whose selected units span `targets`.
///
/// # Errors
///
/// Returns the serialization or write error.
fn write_record(
    scratch: &tempfile::TempDir,
    closure: &[&str],
    metadata_json: &str,
    targets: &[(&str, &[&str])],
) -> eyre::Result<()> {
    let targets: Vec<serde_json::Value> = targets
        .iter()
        .map(|(name, cfg)| serde_json::json!({"name": name, "cfg": cfg}))
        .collect();
    let record = serde_json::json!({
        "format": 4,
        "inputs": "inputs",
        "closure": closure,
        "metadata_json": metadata_json,
        "targets": targets,
        "host": "aarch64-unknown-linux-gnu",
        "host_cfg": ["target_arch=\"aarch64\""],
    });
    write_raw(scratch, &serde_json::to_vec(&record)?)
}

/// A metadata document whose `dual` dependency is both target and host code.
///
/// The fixture has one normal `dual` entry gated to the target and one build
/// entry gated to the host. `dual`'s own dependency on `target-grandchild` is
/// target-gated and its dependency on `host-grandchild` is host-gated, so the
/// two units reach different grandchildren.
fn metadata_with_dual_unit_dependency() -> eyre::Result<String> {
    let mut value: serde_json::Value = serde_json::from_str(&metadata_with(&[
        "dual",
        "target-grandchild",
        "host-grandchild",
    ]))?;
    mark_fixture_manifest(&mut value)?;
    mark_dual_manifest(&mut value)?;
    mark_fixture_edges(&mut value)?;
    mark_dual_edges(&mut value)?;
    Ok(serde_json::to_string(&value)?)
}

/// The synthetic metadata's package list.
fn packages_mut(value: &mut serde_json::Value) -> eyre::Result<&mut Vec<serde_json::Value>> {
    value
        .get_mut("packages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must list packages"))
}

/// The synthetic metadata's resolved nodes.
fn nodes_mut(value: &mut serde_json::Value) -> eyre::Result<&mut Vec<serde_json::Value>> {
    value
        .get_mut("resolve")
        .and_then(|resolve| resolve.get_mut("nodes"))
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must have resolved nodes"))
}

/// Replace the fixture's manifest entries with the two `dual` kinds.
///
/// One manifest entry per section is valid: `[dependencies] dual` and
/// `[build-dependencies] dual` name the same package with different kinds.
fn mark_fixture_manifest(value: &mut serde_json::Value) -> eyre::Result<()> {
    for package in packages_mut(value)? {
        if package.get("name").and_then(serde_json::Value::as_str) != Some(FIXTURE) {
            continue;
        }
        let Some(dependencies) = package
            .get_mut("dependencies")
            .and_then(serde_json::Value::as_array_mut)
        else {
            continue;
        };
        dependencies.retain(|dependency| {
            dependency.get("name").and_then(serde_json::Value::as_str) != Some("dual")
        });
        dependencies.push(manifest_entry(
            "dual",
            None,
            Some("cfg(target_arch = \"x86_64\")"),
        ));
        dependencies.push(manifest_entry(
            "dual",
            Some("build"),
            Some("cfg(target_arch = \"aarch64\")"),
        ));
    }
    Ok(())
}

/// Give `dual` its two gated grandchildren.
fn mark_dual_manifest(value: &mut serde_json::Value) -> eyre::Result<()> {
    for package in packages_mut(value)? {
        if package.get("name").and_then(serde_json::Value::as_str) != Some("dual") {
            continue;
        }
        if let Some(dependencies) = package
            .get_mut("dependencies")
            .and_then(serde_json::Value::as_array_mut)
        {
            *dependencies = vec![
                manifest_entry(
                    "target-grandchild",
                    None,
                    Some("cfg(target_arch = \"x86_64\")"),
                ),
                manifest_entry(
                    "host-grandchild",
                    None,
                    Some("cfg(target_arch = \"aarch64\")"),
                ),
            ];
        }
    }
    Ok(())
}

/// One manifest dependency entry for `name`.
fn manifest_entry(name: &str, kind: Option<&str>, target: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "source": null,
        "req": "*",
        "kind": kind,
        "rename": null,
        "optional": false,
        "uses_default_features": true,
        "features": [],
        "target": target,
        "registry": null
    })
}

/// Give the fixture node one `dual` edge with both active kinds.
fn mark_fixture_edges(value: &mut serde_json::Value) -> eyre::Result<()> {
    for node in nodes_mut(value)? {
        if node.get("id").and_then(serde_json::Value::as_str) != Some(&package_id(FIXTURE)) {
            continue;
        }
        set(
            node,
            "deps",
            serde_json::json!([{
                "name": "dual",
                "pkg": package_id("dual"),
                "dep_kinds": [
                    {"kind": null, "target": "cfg(target_arch = \"x86_64\")"},
                    {"kind": "build", "target": "cfg(target_arch = \"aarch64\")"},
                ],
            }]),
        );
    }
    Ok(())
}

/// Give `dual` one edge per grandchild, gated to its own unit.
fn mark_dual_edges(value: &mut serde_json::Value) -> eyre::Result<()> {
    for node in nodes_mut(value)? {
        if node.get("id").and_then(serde_json::Value::as_str) != Some(&package_id("dual")) {
            continue;
        }
        set(
            node,
            "deps",
            serde_json::json!([
                {
                    "name": "target_grandchild",
                    "pkg": package_id("target-grandchild"),
                    "dep_kinds": [
                        {"kind": null, "target": "cfg(target_arch = \"x86_64\")"},
                    ],
                },
                {
                    "name": "host_grandchild",
                    "pkg": package_id("host-grandchild"),
                    "dep_kinds": [
                        {"kind": null, "target": "cfg(target_arch = \"aarch64\")"},
                    ],
                },
            ]),
        );
    }
    Ok(())
}

/// Replace one field of an object.
fn set(value: &mut serde_json::Value, key: &str, replacement: serde_json::Value) {
    if let Some(object) = value.as_object_mut() {
        object.insert(key.to_owned(), replacement);
    }
}
