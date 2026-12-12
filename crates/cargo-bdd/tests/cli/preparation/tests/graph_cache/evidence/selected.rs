//! A selected-target dependency the closure must declare.
//!
//! The fixture can reach a dependency through an enabled feature or a
//! target-gated edge. Both are part of the selected tree, so a closure that
//! omits one leaves compiled units outside the declaration.

use rstest::rstest;

use super::{super::write_raw, fixture_root, metadata_with, package_id, scratch};
use crate::preparation::graph_cache::load;

/// A dependency selected through an enabled feature or a target-gated edge.
struct SelectedDependency<'a> {
    /// Whether the manifest entry is optional.
    optional: bool,
    /// The target the edge is gated to, if any.
    target: Option<&'a str>,
}

/// The dependency the fixture selects in these cases.
const SELECTED_NAME: &str = "i18n-embed";

/// A metadata document whose dependency is optional or target-gated.
///
/// The fixture enables the `selected` feature, whose definition activates the
/// dependency with `dep:<name>`. An optional dependency is therefore in the
/// selected tree even though its manifest entry says `optional = true`; a
/// target-gated entry is selected when its platform matches `target`.
///
/// # Errors
///
/// Returns the metadata parse or serialization error, and the shape error when
/// the synthetic document lacks a package list or resolved nodes.
fn metadata_with_selected_dependency(optional: bool, target: Option<&str>) -> eyre::Result<String> {
    let fixture = crate::preparation::FIXTURE_PACKAGE;
    let mut value: serde_json::Value =
        serde_json::from_str(&metadata_with(&["rstest-bdd", SELECTED_NAME]))?;
    let selected = SelectedDependency { optional, target };
    mark_registry_package(&mut value, SELECTED_NAME)?;
    activate_fixture_dependency(&mut value, fixture, &selected)?;
    select_fixture_edges(&mut value, fixture, &selected)?;
    Ok(serde_json::to_string(&value)?)
}

/// The synthetic metadata's package list.
fn packages_mut(value: &mut serde_json::Value) -> eyre::Result<&mut Vec<serde_json::Value>> {
    value
        .get_mut("packages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must list packages"))
}

/// Insert `replacement` under `key` when the value is an object.
fn set(value: &mut serde_json::Value, key: &str, replacement: serde_json::Value) {
    if let Some(object) = value.as_object_mut() {
        object.insert(key.to_owned(), replacement);
    }
}

/// Mark `name` as a registry package.
fn mark_registry_package(value: &mut serde_json::Value, name: &str) -> eyre::Result<()> {
    for package in packages_mut(value)? {
        if package.get("name").and_then(serde_json::Value::as_str) == Some(name) {
            set(
                package,
                "source",
                serde_json::Value::String(
                    "registry+https://github.com/rust-lang/crates.io-index".to_owned(),
                ),
            );
        }
    }
    Ok(())
}

/// Enable the fixture feature that activates the selected dependency.
fn activate_fixture_dependency(
    value: &mut serde_json::Value,
    fixture: &str,
    selected: &SelectedDependency,
) -> eyre::Result<()> {
    for package in packages_mut(value)? {
        if package.get("name").and_then(serde_json::Value::as_str) != Some(fixture) {
            continue;
        }
        set(
            package,
            "features",
            serde_json::json!({"selected": [format!("dep:{SELECTED_NAME}")]}),
        );
        activate_manifest_entry(package, selected);
    }
    Ok(())
}

/// Mark the fixture's manifest entry as optional and target-gated.
fn activate_manifest_entry(package: &mut serde_json::Value, selected: &SelectedDependency) {
    let Some(dependencies) = package
        .get_mut("dependencies")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return;
    };
    for dependency in dependencies {
        if dependency.get("name").and_then(serde_json::Value::as_str) != Some(SELECTED_NAME) {
            continue;
        }
        set(
            dependency,
            "optional",
            serde_json::Value::Bool(selected.optional),
        );
        if let Some(target) = selected.target {
            set(
                dependency,
                "target",
                serde_json::Value::String(target.to_owned()),
            );
        }
    }
}

/// Mark the fixture's resolved edge as feature-selected or target-gated.
fn select_fixture_edges(
    value: &mut serde_json::Value,
    fixture: &str,
    selected: &SelectedDependency,
) -> eyre::Result<()> {
    let nodes = value
        .get_mut("resolve")
        .and_then(|resolve| resolve.get_mut("nodes"))
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must have resolved nodes"))?;
    for node in nodes {
        if node.get("id").and_then(serde_json::Value::as_str) != Some(&package_id(fixture)) {
            continue;
        }
        set(node, "features", serde_json::json!(["selected"]));
        mark_target_gate(node, selected);
    }
    Ok(())
}

/// Apply the selected target to the fixture's resolved edge.
fn mark_target_gate(node: &mut serde_json::Value, selected: &SelectedDependency) {
    let Some(target) = selected.target else {
        return;
    };
    let Some(deps) = node
        .get_mut("deps")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return;
    };
    for dependency in deps {
        // A resolved dependency names its library target, which replaces
        // hyphens with underscores; the manifest key may use hyphens.
        let normalized = SELECTED_NAME.replace('-', "_");
        if dependency.get("name").and_then(serde_json::Value::as_str) != Some(normalized.as_str()) {
            continue;
        }
        let Some(kinds) = dependency
            .get_mut("dep_kinds")
            .and_then(serde_json::Value::as_array_mut)
        else {
            continue;
        };
        if let Some(kind) = kinds.first_mut() {
            set(kind, "target", serde_json::Value::String(target.to_owned()));
        }
    }
}

/// Write a record whose target does not match the selected dependency.
fn assert_unmatched_target_admits(scratch: &tempfile::TempDir) -> eyre::Result<()> {
    let root = fixture_root(scratch)?;
    let metadata = metadata_with_selected_dependency(false, Some("x86_64-unknown-linux-gnu"))?;
    let record = serde_json::json!({
        "format": 4,
        "inputs": "inputs",
        "closure": ["rstest-bdd"],
        "metadata_json": metadata,
        "targets": [{"name": "aarch64-unknown-linux-gnu", "cfg": []}],
        "host": "",
        "host_cfg": [],
    });
    write_raw(scratch, &serde_json::to_vec(&record)?)?;
    load(root, "inputs")?
        .ok_or_else(|| eyre::eyre!("a dependency gated to another target must not be required"))?;
    Ok(())
}

#[rstest]
fn a_dependency_gated_to_another_target_is_not_required(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    assert_unmatched_target_admits(&scratch?)
}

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

/// Assert that omitting the selected dependency is refused at admission.
///
/// # Errors
///
/// Returns the record write or read error, and fails when the record is
/// admitted instead of refused.
fn assert_selected_dependency_refused(
    scratch: &tempfile::TempDir,
    optional: bool,
    target: Option<&str>,
) -> eyre::Result<()> {
    let root = fixture_root(scratch)?;
    let metadata = metadata_with_selected_dependency(optional, target)?;
    let targets = target.map_or_else(Vec::new, |name| {
        vec![serde_json::json!({"name": name, "cfg": []})]
    });
    let record = serde_json::json!({
        "format": 4,
        "inputs": "inputs",
        "closure": ["rstest-bdd"],
        "metadata_json": metadata,
        "targets": targets,
        "host": "",
        "host_cfg": [],
    });
    write_raw(scratch, &serde_json::to_vec(&record)?)?;
    let Err(error) = load(root, "inputs") else {
        return Err(eyre::eyre!(
            "an omitted selected dependency must be refused"
        ));
    };
    let text = format!("{error:#}");
    assert!(
        text.contains("a package the selected target resolves"),
        "the error must name the omitted dependency: {text}"
    );
    Ok(())
}

#[rstest]
fn an_omitted_optional_dependency_activated_by_a_feature_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    assert_selected_dependency_refused(&scratch?, true, None)
}

#[rstest]
fn an_omitted_target_gated_dependency_for_the_selected_target_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    assert_selected_dependency_refused(&scratch?, false, Some("x86_64-unknown-linux-gnu"))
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
