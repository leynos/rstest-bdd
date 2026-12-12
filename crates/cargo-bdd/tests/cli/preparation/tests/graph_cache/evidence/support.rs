//! Synthetic graph evidence shared by the refusal cases.
//!
//! The helpers write metadata documents and raw records that admission must
//! refuse. They live here rather than beside one case so every refusal test
//! compares against the same synthetic evidence.

use super::super::{metadata_with, package_id, write_raw};

/// Remove the resolved node for `name` from a metadata document.
///
/// The package stays listed and any edge that names it stays in place, so the
/// result is a graph with an unresolved id rather than a different graph.
fn without_resolved_node(metadata: &str, name: &str) -> eyre::Result<String> {
    let mut value: serde_json::Value = serde_json::from_str(metadata)?;
    let id = serde_json::Value::String(package_id(name));
    let nodes = value
        .get_mut("resolve")
        .and_then(|resolve| resolve.get_mut("nodes"))
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must have resolved nodes"))?;
    nodes.retain(|node| node.get("id") != Some(&id));
    Ok(serde_json::to_string(&value)?)
}

/// A metadata document whose dependency id has no resolved node.
pub(super) fn metadata_without_dependency_node(name: &str) -> eyre::Result<String> {
    without_resolved_node(&metadata_with(&[name]), name)
}

/// A metadata document whose resolve root has no node.
pub(super) fn metadata_without_root_node() -> eyre::Result<String> {
    let fixture = crate::preparation::FIXTURE_PACKAGE;
    without_resolved_node(&metadata_with(&["rstest-bdd"]), fixture)
}

/// A metadata document with an unconditional registry dependency.
pub(super) fn metadata_with_registry_dependency(name: &str) -> eyre::Result<String> {
    let mut value: serde_json::Value = serde_json::from_str(&metadata_with(&["rstest-bdd", name]))?;
    let packages = value
        .get_mut("packages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must list packages"))?;
    for package in packages {
        if package.get("name").and_then(serde_json::Value::as_str) == Some(name) {
            package["source"] = serde_json::Value::String(
                "registry+https://github.com/rust-lang/crates.io-index".to_owned(),
            );
        }
    }
    Ok(serde_json::to_string(&value)?)
}

/// Write a record for `"inputs"`, bypassing [`store`]'s validation.
///
/// # Errors
///
/// Returns the serialization or write error.
pub(super) fn write_record(
    scratch: &tempfile::TempDir,
    closure: &[&str],
    metadata_json: &str,
) -> eyre::Result<()> {
    write_record_for_target(scratch, closure, metadata_json, "")
}

/// Write a format-2 record for `"inputs"` with a selected target.
pub(super) fn write_record_for_target(
    scratch: &tempfile::TempDir,
    closure: &[&str],
    metadata_json: &str,
    target: &str,
) -> eyre::Result<()> {
    let record = serde_json::json!({
        "format": 3,
        "inputs": "inputs",
        "closure": closure,
        "metadata_json": metadata_json,
        "target": target,
        "cfg": [],
        "host": "",
        "host_cfg": [],
    });
    write_raw(scratch, &serde_json::to_vec(&record)?)
}
