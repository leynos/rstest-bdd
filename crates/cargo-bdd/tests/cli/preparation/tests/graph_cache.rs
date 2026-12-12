//! Admission, staleness and diagnostics for the cached fixture graph.
//!
//! Every case here drives the production functions: the record is written and
//! read through `store` and `load`, the admission decision goes through
//! `load_or_resolve`, and the live resolver is always injected so no case
//! spawns a package-resolving Cargo. That is the property the cache exists to
//! provide, so the tests must not reintroduce the dependency they are proving
//! unnecessary.
//!
//! The shared scratch directory and graph fixtures live here; the cases are
//! grouped by concern in the `admission` and `key` submodules.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::fixture;
use rstest_bdd_harness::nested_cargo;

use super::{super::budget::Inputs, FixtureGraph, record::GRAPH_FILE};

#[path = "graph_cache/admission.rs"]
mod admission;
#[path = "graph_cache/composition.rs"]
mod composition;
#[path = "graph_cache/environment.rs"]
mod environment;
#[path = "graph_cache/evidence.rs"]
mod evidence;
#[path = "graph_cache/key.rs"]
mod key;
#[path = "graph_cache/warmup.rs"]
mod warmup;

/// A fallible scratch directory shared by the cases.
///
/// A fixture rather than a `#[test]`-local `tempfile::tempdir()` so the
/// directory's ownership and every temporary failure have one home. The
/// fixture returns the result rather than unwrapping it: a fixture is
/// arrangement, not a test verdict.
#[fixture]
fn scratch() -> std::io::Result<tempfile::TempDir> {
    // The comment keeps rustfmt's `fn_single_line` from collapsing the body,
    // which `#[fixture]` expansion then rejects as unnecessary braces.
    tempfile::tempdir()
}

/// The scratch directory as the UTF-8 path the record I/O takes.
///
/// # Errors
///
/// Returns an error when the temporary path is not valid UTF-8.
fn fixture_root(scratch: &tempfile::TempDir) -> eyre::Result<&Utf8Path> {
    Utf8Path::from_path(scratch.path())
        .ok_or_else(|| eyre::eyre!("the temporary directory path must be valid UTF-8"))
}

/// The package id a fixture dependency would carry.
fn package_id(name: &str) -> String { format!("path+file:///fixture#{name}@0.0.0") }

/// A complete package entry for a fixture dependency.
fn package(name: &str) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "version": "0.0.0",
        "id": package_id(name),
        "source": null,
        "description": null,
        "dependencies": [],
        "license": null,
        "license_file": null,
        "targets": [{
            "name": name.replace('-', "_"),
            "kind": ["lib"],
            "crate_types": ["lib"],
            "required-features": [],
            "src_path": format!("/fixture/{name}/src/lib.rs"),
            "edition": "2021"
        }],
        "features": {},
        "manifest_path": format!("/fixture/{name}/Cargo.toml"),
        "categories": [],
        "keywords": [],
        "readme": null,
        "repository": null,
        "homepage": null,
        "documentation": null,
        "edition": "2021",
        "metadata": null,
        "links": null,
        "publish": null,
        "default_run": null
    })
}

/// A metadata document whose fixture reaches every name in `names`.
fn metadata_with(names: &[&str]) -> String {
    let fixture = crate::preparation::FIXTURE_PACKAGE;
    let fixture_id = package_id(fixture);
    let mut manifest_dependencies = Vec::new();
    let mut packages = vec![package(fixture)];
    let mut nodes = Vec::new();
    let mut dependencies = Vec::new();
    let mut deps = Vec::new();
    for name in names {
        if *name == fixture {
            continue;
        }
        manifest_dependencies.push(serde_json::json!({
            "name": name,
            "source": null,
            "req": "*",
            "kind": null,
            "rename": null,
            "optional": false,
            "uses_default_features": true,
            "features": [],
            "target": null,
            "registry": null
        }));
        packages.push(package(name));
        nodes.push(serde_json::json!({
            "id": package_id(name),
            "deps": [],
            "dependencies": [],
            "features": []
        }));
        dependencies.push(package_id(name));
        deps.push(serde_json::json!({
            "name": name.replace('-', "_"),
            "pkg": package_id(name),
            "dep_kinds": [{"kind": null, "target": null}]
        }));
    }
    if let Some(fixture_package) = packages.first_mut() {
        fixture_package["dependencies"] = serde_json::Value::Array(manifest_dependencies);
    }
    nodes.insert(
        0,
        serde_json::json!({
            "id": fixture_id,
            "deps": deps,
            "dependencies": dependencies,
            "features": []
        }),
    );
    serde_json::json!({
        "packages": packages,
        "workspace_members": [fixture_id.clone()],
        "resolve": {"nodes": nodes, "root": fixture_id},
        "workspace_root": "/fixture",
        "target_directory": "/fixture/target",
        "build_directory": null,
        "version": 1
    })
    .to_string()
}

/// A parseable fixture graph that does not reach the closure it carries.
///
/// The fixture is the resolve root, but its node has no dependency edges, so
/// the closure's `rstest-bdd` package is not reachable evidence.
const METADATA_WITHOUT_REACHABLE_DEPENDENCY: &str = concat!(
    r#"{"packages":[{"name":"rstest-bdd-cli-fixture","version":"0.0.0","#,
    r#""id":"path+file:///fixture#rstest-bdd-cli-fixture@0.0.0","source":null,"#,
    r#""description":null,"dependencies":[],"license":null,"license_file":null,"#,
    r#""targets":[{"name":"rstest-bdd-cli-fixture","kind":["lib"],"#,
    r#""crate_types":["lib"],"required-features":[],"src_path":"/fixture/src/lib.rs","#,
    r#""edition":"2021"}],"features":{},"manifest_path":"/fixture/Cargo.toml","#,
    r#""categories":[],"keywords":[],"readme":null,"repository":null,"homepage":null,"#,
    r#""documentation":null,"edition":"2021","metadata":null,"links":null,"#,
    r#""publish":null,"default_run":null}],"#,
    r#""workspace_members":["path+file:///fixture#rstest-bdd-cli-fixture@0.0.0"],"#,
    r#""resolve":{"nodes":[{"#,
    r#""id":"path+file:///fixture#rstest-bdd-cli-fixture@0.0.0","deps":[],"#,
    r#""dependencies":[],"features":[]}],"#,
    r#""root":"path+file:///fixture#rstest-bdd-cli-fixture@0.0.0"},"#,
    r#""workspace_root":"/fixture","target_directory":"/fixture/target","#,
    r#""build_directory":null,"version":1}"#
);

/// A parseable metadata document that does not describe the fixture.
///
/// Admission must refuse it: parsing alone is not evidence that the resolved
/// graph belongs to the fixture the ownership regression reads.
const METADATA_WITHOUT_FIXTURE: &str = concat!(
    r#"{"packages":[],"workspace_members":[],"resolve":null,"#,
    r#""workspace_root":"/fixture","target_directory":"/fixture/target","#,
    r#""build_directory":null,"version":1}"#
);

/// A graph with the given closure and complete, reachable evidence.
fn graph(closure: &[&str]) -> FixtureGraph {
    FixtureGraph {
        closure: closure.iter().map(|name| (*name).to_owned()).collect(),
        metadata_json: metadata_with(closure),
        target: String::new(),
        cfg: Vec::new(),
    }
}

/// The closure's names, for comparison with a literal.
fn names(graph: &FixtureGraph) -> Vec<&str> { graph.closure().iter().map(String::as_str).collect() }

/// Write raw bytes as the record, bypassing [`store`]'s valid encoding.
///
/// # Errors
///
/// Returns the error from opening the scratch directory or writing the file.
fn write_raw(scratch: &tempfile::TempDir, contents: &[u8]) -> eyre::Result<()> {
    let directory = Dir::open_ambient_dir(fixture_root(scratch)?, ambient_authority())?;
    directory.write(GRAPH_FILE, contents)?;
    Ok(())
}

/// The family inputs with the given child environment variables.
///
/// # Errors
///
/// As [`nested_cargo::env_from_vars`].
fn inputs_with_vars(variables: Vec<(OsString, OsString)>) -> eyre::Result<Inputs> {
    let environment = nested_cargo::env_from_vars(
        variables,
        Some(Path::new("/fixture-target")),
        nested_cargo::ProfileDestination::Caller,
    )?;
    Ok((
        environment,
        PathBuf::from("/fixture-target"),
        "inputs".to_owned(),
    ))
}

/// The family inputs with the given target selection.
///
/// # Errors
///
/// As [`nested_cargo::env_from_vars`].
fn inputs_with_target(target: Option<&str>) -> eyre::Result<Inputs> {
    let variables = target
        .map(|target| vec![(OsString::from("CARGO_BUILD_TARGET"), OsString::from(target))])
        .unwrap_or_default();
    inputs_with_vars(variables)
}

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
fn metadata_without_dependency_node(name: &str) -> eyre::Result<String> {
    without_resolved_node(&metadata_with(&[name]), name)
}

/// A metadata document whose resolve root has no node.
fn metadata_without_root_node() -> eyre::Result<String> {
    let fixture = crate::preparation::FIXTURE_PACKAGE;
    without_resolved_node(&metadata_with(&["rstest-bdd"]), fixture)
}

/// A metadata document with an unconditional registry dependency.
fn metadata_with_registry_dependency(name: &str) -> eyre::Result<String> {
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
fn write_record(
    scratch: &tempfile::TempDir,
    closure: &[&str],
    metadata_json: &str,
) -> eyre::Result<()> {
    write_record_for_target(scratch, closure, metadata_json, "")
}

/// Write a format-2 record for `"inputs"` with a selected target.
fn write_record_for_target(
    scratch: &tempfile::TempDir,
    closure: &[&str],
    metadata_json: &str,
    target: &str,
) -> eyre::Result<()> {
    let record = serde_json::json!({
        "format": 2,
        "inputs": "inputs",
        "closure": closure,
        "metadata_json": metadata_json,
        "target": target,
        "cfg": [],
    });
    write_raw(scratch, &serde_json::to_vec(&record)?)
}
