//! Contract that the GPUI adapter has no production edge to the runtime crate.
//!
//! The adapter needs the runtime's panic renderer, which would pull the facade
//! and its procedural macros into every GPUI user's build. The harness owns that
//! renderer instead, so this test pins the resulting graph: `rstest-bdd` may be
//! a development dependency, because generated test bodies name runtime items,
//! but it must never be a normal or build dependency.

use std::{
    collections::{HashMap, HashSet},
    process::Command,
    time::Duration,
};

use cargo_metadata::{Dependency, DependencyKind, Metadata, MetadataCommand};
use rstest_bdd_harness::nested_cargo::run_bounded_with_timeout;

/// Wall-clock bound for the manifest probe.
///
/// Aligned below Nextest's 60-second hang detector: the helper kills and reaps
/// the child and drains its captured output within a couple of seconds, so its
/// cleanup completes before the runner would terminate the whole test. A probe
/// that exceeds this bound fails with the captured stderr instead of a generic
/// runner timeout.
const METADATA_TIMEOUT: Duration = Duration::from_secs(50);

/// The `cargo metadata` command for this crate's manifest, before the caller
/// applies its time bound.
fn metadata_command() -> Command {
    MetadataCommand::new()
        .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .no_deps()
        .cargo_command()
}

/// The adapter's declared dependencies, read without resolving the graph.
///
/// `--no-deps` keeps this check independent of the package cache and of any
/// sibling build. The probe runs through the harness's bounded runner, which
/// drains both output pipes and kills the child, and its descendants, on
/// timeout.
fn adapter_dependencies() -> Result<Vec<Dependency>, Box<dyn std::error::Error>> {
    let mut command = metadata_command();
    let output = run_bounded_with_timeout(&mut command, METADATA_TIMEOUT)?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata must read the adapter manifest; status {:?}; stderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
        )
        .into());
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout)?;
    let package = metadata
        .packages
        .iter()
        .find(|package| package.name == "rstest-bdd-harness-gpui")
        .ok_or("metadata must include the adapter package")?;

    Ok(package.dependencies.clone())
}

#[test]
fn gpui_adapter_has_no_production_dependency_on_the_runtime()
-> Result<(), Box<dyn std::error::Error>> {
    let production_edges: Vec<_> = adapter_dependencies()?
        .into_iter()
        .filter(|dependency| dependency.name == "rstest-bdd")
        .filter(|dependency| {
            matches!(
                dependency.kind,
                DependencyKind::Normal | DependencyKind::Build | DependencyKind::Unknown
            )
        })
        .collect();

    assert!(
        production_edges.is_empty(),
        concat!(
            "rstest-bdd-harness-gpui must keep rstest-bdd as a development-only ",
            "dependency; found production edges: {:?}",
        ),
        production_edges,
    );

    Ok(())
}

#[test]
fn gpui_adapter_enables_the_harness_localization_feature() -> Result<(), Box<dyn std::error::Error>>
{
    let harness = adapter_dependencies()?
        .into_iter()
        .find(|dependency| {
            dependency.name == "rstest-bdd-harness" && dependency.kind == DependencyKind::Normal
        })
        .ok_or("the adapter must declare a normal rstest-bdd-harness dependency")?;

    assert!(
        harness
            .features
            .iter()
            .any(|feature| feature == "localization"),
        concat!(
            "the panic renderer and its catalogue are gated by the harness ",
            "localization feature; enabled features: {:?}",
        ),
        harness.features,
    );

    Ok(())
}

/// Metadata for every workspace member, read without resolving the graph.
///
/// The same bounded `--no-deps` probe the other tests use. Resolution through
/// `cargo metadata` runs a `rustc --print` target probe that waits in the
/// shared compile-admission queue, so a resolved graph is not a usable test
/// input on a busy host; the declared manifests are.
fn workspace_metadata() -> Result<Metadata, Box<dyn std::error::Error>> {
    let mut command = MetadataCommand::new()
        .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .no_deps()
        .cargo_command();
    let output = run_bounded_with_timeout(&mut command, METADATA_TIMEOUT)?;
    assert!(
        output.status.success(),
        "cargo metadata must read the workspace manifests; status {:?}; stderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr),
    );

    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Workspace packages reachable from this crate over normal and build edges.
///
/// Development edges are excluded on purpose: they are the adapter's own test
/// toolchain and never enter a consumer's build. Reachability is computed over
/// the members' declared manifests, which is sufficient because every crate in
/// this workspace that could carry the facade is itself a member. Reaching
/// `rstest-bdd` or `rstest-bdd-macros` would put the facade and its procedural
/// macros back into every GPUI user's graph.
fn consumer_graph_packages() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let metadata = workspace_metadata()?;
    let declared: HashMap<&str, Vec<&str>> = metadata
        .packages
        .iter()
        .map(|package| {
            let edges = package
                .dependencies
                .iter()
                .filter(|dependency| {
                    matches!(
                        dependency.kind,
                        DependencyKind::Normal | DependencyKind::Build | DependencyKind::Unknown
                    )
                })
                .map(|dependency| dependency.name.as_str())
                .collect();
            (package.name.as_str(), edges)
        })
        .collect();
    let members: HashSet<&str> = declared.keys().copied().collect();
    let mut reachable = HashSet::new();
    let mut pending = vec!["rstest-bdd-harness-gpui"];
    while let Some(name) = pending.pop() {
        if !reachable.insert(name) {
            continue;
        }
        if let Some(edges) = declared.get(name) {
            pending.extend(edges.iter().copied().filter(|edge| members.contains(edge)));
        }
    }
    Ok(reachable.into_iter().map(str::to_owned).collect())
}

#[test]
fn gpui_consumer_graph_excludes_the_runtime() -> Result<(), Box<dyn std::error::Error>> {
    let reachable = consumer_graph_packages()?;

    assert!(
        reachable
            .iter()
            .any(|package| package == "rstest-bdd-harness"),
        "the consumer graph walk must reach the harness, proving it is not vacuous",
    );
    for forbidden in ["rstest-bdd", "rstest-bdd-macros"] {
        assert!(
            !reachable.iter().any(|package| package == forbidden),
            concat!(
                "the adapter's normal and build graph must not reach `{}`, but the ",
                "resolved consumer graph includes it",
            ),
            forbidden,
        );
    }

    Ok(())
}
