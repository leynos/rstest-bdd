//! Host- and target-evaluated edges in the selected walk.
//!
//! An edge gated to the host architecture is evaluated against the recorded
//! host cfg, a target-gated edge against the selected target, and a build
//! dependency against the host even when its parent is a target unit.

use rstest::rstest;

use super::{
    super::write_raw,
    fixture_root,
    metadata_with,
    package_id,
    scratch,
    selected::{packages_mut, set},
};
use crate::preparation::graph_cache::load;

/// A metadata document with host- and target-evaluated dependencies.
///
/// The fixture's build dependency is gated to the host architecture, one
/// normal dependency to the target architecture, and another normal dependency
/// to the host architecture. A selected-target walk must include the first and
/// second and exclude the third.
pub(super) fn metadata_with_host_dependencies() -> eyre::Result<String> {
    let fixture = crate::preparation::FIXTURE_PACKAGE;
    let mut value: serde_json::Value =
        serde_json::from_str(&metadata_with(&["host-dep", "target-dep", "host-only-dep"]))?;
    mark_fixture_manifest_dependencies(&mut value, fixture)?;
    mark_fixture_resolved_edges(&mut value, fixture)?;
    Ok(serde_json::to_string(&value)?)
}

/// Mark the fixture's manifest entries as build, target-gated or host-gated.
fn mark_fixture_manifest_dependencies(
    value: &mut serde_json::Value,
    fixture: &str,
) -> eyre::Result<()> {
    for package in packages_mut(value)? {
        if package.get("name").and_then(serde_json::Value::as_str) != Some(fixture) {
            continue;
        }
        let Some(dependencies) = package
            .get_mut("dependencies")
            .and_then(serde_json::Value::as_array_mut)
        else {
            continue;
        };
        for dependency in dependencies {
            mark_manifest_dependency(dependency);
        }
    }
    Ok(())
}

/// Mark one fixture manifest entry.
fn mark_manifest_dependency(dependency: &mut serde_json::Value) {
    match dependency.get("name").and_then(serde_json::Value::as_str) {
        Some("host-dep") => {
            set(
                dependency,
                "kind",
                serde_json::Value::String("build".to_owned()),
            );
            set(
                dependency,
                "target",
                serde_json::Value::String("cfg(target_arch = \"aarch64\")".to_owned()),
            );
        }
        Some("target-dep") => set(
            dependency,
            "target",
            serde_json::Value::String("cfg(target_arch = \"x86_64\")".to_owned()),
        ),
        Some("host-only-dep") => set(
            dependency,
            "target",
            serde_json::Value::String("cfg(target_arch = \"aarch64\")".to_owned()),
        ),
        _ => {}
    }
}

/// Mark the fixture's resolved edges with their kinds and platforms.
fn mark_fixture_resolved_edges(value: &mut serde_json::Value, fixture: &str) -> eyre::Result<()> {
    let nodes = value
        .get_mut("resolve")
        .and_then(|resolve| resolve.get_mut("nodes"))
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must have resolved nodes"))?;
    for node in nodes {
        if node.get("id").and_then(serde_json::Value::as_str) != Some(&package_id(fixture)) {
            continue;
        }
        let Some(deps) = node
            .get_mut("deps")
            .and_then(serde_json::Value::as_array_mut)
        else {
            continue;
        };
        for dependency in deps {
            mark_resolved_dependency(dependency);
        }
    }
    Ok(())
}

/// Mark one fixture resolved edge.
fn mark_resolved_dependency(dependency: &mut serde_json::Value) {
    let (kind, target) = match dependency.get("name").and_then(serde_json::Value::as_str) {
        Some("host_dep") => (Some("build"), "cfg(target_arch = \"aarch64\")"),
        Some("target_dep") => (None, "cfg(target_arch = \"x86_64\")"),
        Some("host_only_dep") => (None, "cfg(target_arch = \"aarch64\")"),
        _ => return,
    };
    let Some(kinds) = dependency
        .get_mut("dep_kinds")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return;
    };
    if let Some(info) = kinds.first_mut() {
        if let Some(kind) = kind {
            set(info, "kind", serde_json::Value::String(kind.to_owned()));
        }
        set(info, "target", serde_json::Value::String(target.to_owned()));
    }
}

#[rstest]
fn a_build_dependency_is_evaluated_against_the_host_cfg(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The build dependency is gated to the host architecture and the other two
    // normal dependencies to the target and host architectures. Using one cfg
    // for every edge would either omit the build dependency or require the
    // host-only normal one, so both the accepted and refused cases discriminate
    // the host-aware walk.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let mut record = serde_json::json!({
        "format": 4,
        "inputs": "inputs",
        "closure": ["host-dep", "target-dep"],
        "metadata_json": metadata_with_host_dependencies()?,
        "targets": [{
            "name": "x86_64-unknown-linux-gnu",
            "cfg": ["target_arch=\"x86_64\""],
        }],
        "host": "aarch64-unknown-linux-gnu",
        "host_cfg": ["target_arch=\"aarch64\""],
    });
    write_raw(&scratch, &serde_json::to_vec(&record)?)?;
    load(root, "inputs")?.ok_or_else(|| eyre::eyre!("the selected record must be admitted"))?;

    set(&mut record, "closure", serde_json::json!(["target-dep"]));
    write_raw(&scratch, &serde_json::to_vec(&record)?)?;
    let error =
        load(root, "inputs").expect_err("omitting the host build dependency must be refused");
    assert!(
        format!("{error:#}").contains("a package the selected target resolves"),
        "the refusal must name the omitted build dependency: {error:#}"
    );
    Ok(())
}
