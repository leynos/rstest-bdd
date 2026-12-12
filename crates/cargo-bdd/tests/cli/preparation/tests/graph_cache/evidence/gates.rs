//! Successive edges gated to incompatible targets.
//!
//! Cargo keeps the compile kind with each path through the tree, so a child
//! gated to another target is not selected merely because that target was also
//! requested at the root.

use rstest::rstest;

use super::{
    fixture_root,
    metadata_with,
    package_id,
    scratch,
    units::{FIXTURE, manifest_entry, nodes_mut, packages_mut, set, write_record},
};
use crate::preparation::graph_cache::load;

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

/// One gated edge: the package, its dependency and the target it requires.
struct Gate<'a> {
    /// The package whose manifest and node are rewritten.
    package: &'a str,
    /// The dependency's manifest name.
    dependency: &'a str,
    /// The dependency's resolved, normalized name.
    normalized: &'a str,
    /// The architecture the edge is gated to.
    arch: &'a str,
}

/// A metadata document whose successive edges gate different targets.
///
/// The fixture reaches `parent-holder` only on x86_64, and `parent-holder`
/// reaches `wrong-child` only on aarch64, so neither target's tree selects the
/// whole path.
fn metadata_with_mismatched_gates() -> eyre::Result<String> {
    let mut value: serde_json::Value =
        serde_json::from_str(&metadata_with(&["parent-holder", "wrong-child"]))?;
    let fixture = Gate {
        package: FIXTURE,
        dependency: "parent-holder",
        normalized: "parent_holder",
        arch: "x86_64",
    };
    let holder = Gate {
        package: "parent-holder",
        dependency: "wrong-child",
        normalized: "wrong_child",
        arch: "aarch64",
    };
    for gate in [&fixture, &holder] {
        mark_manifest(&mut value, gate)?;
        mark_edge(&mut value, gate)?;
    }
    Ok(serde_json::to_string(&value)?)
}

/// Gate one package's manifest entry to the gate's architecture.
fn mark_manifest(value: &mut serde_json::Value, gate: &Gate<'_>) -> eyre::Result<()> {
    let target = format!("cfg(target_arch = \"{}\")", gate.arch);
    if let Some(package) = packages_mut(value)?
        .iter_mut()
        .find(|package| named(package, gate.package))
    {
        set(
            package,
            "dependencies",
            serde_json::json!([manifest_entry(gate.dependency, None, Some(&target))]),
        );
    }
    Ok(())
}

/// Give one package's node the gated edge to its dependency.
fn mark_edge(value: &mut serde_json::Value, gate: &Gate<'_>) -> eyre::Result<()> {
    let package = package_id(gate.package);
    let dependency = package_id(gate.dependency);
    let target = format!("cfg(target_arch = \"{}\")", gate.arch);
    if let Some(node) = nodes_mut(value)?
        .iter_mut()
        .find(|node| identified(node, &package))
    {
        set(node, "dependencies", serde_json::json!([dependency]));
        set(
            node,
            "deps",
            serde_json::json!([{
                "name": gate.normalized,
                "pkg": package_id(gate.dependency),
                "dep_kinds": [{"kind": null, "target": target}],
            }]),
        );
    }
    Ok(())
}

/// Whether a package entry is named `name`.
fn named(package: &serde_json::Value, name: &str) -> bool {
    package.get("name").and_then(serde_json::Value::as_str) == Some(name)
}

/// Whether a resolved node is for `id`.
fn identified(node: &serde_json::Value, id: &str) -> bool {
    node.get("id").and_then(serde_json::Value::as_str) == Some(id)
}
