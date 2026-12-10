//! Contract that the GPUI adapter has no production edge to the runtime crate.
//!
//! The adapter needs the runtime's panic renderer, which would pull the facade
//! and its procedural macros into every GPUI user's build. The harness owns that
//! renderer instead, so this test pins the resulting graph: `rstest-bdd` may be
//! a development dependency, because generated test bodies name runtime items,
//! but it must never be a normal or build dependency.

use std::{process::Command, time::Duration};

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
fn adapter_dependencies() -> Vec<Dependency> {
    let mut command = metadata_command();
    let output = run_bounded_with_timeout(&mut command, METADATA_TIMEOUT)
        .unwrap_or_else(|error| panic!("cargo metadata must read the adapter manifest: {error}"));
    assert!(
        output.status.success(),
        "cargo metadata must read the adapter manifest; status {:?}; stderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr),
    );
    let metadata: Metadata = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("cargo metadata output must parse: {error}"));
    let Some(package) = metadata
        .packages
        .iter()
        .find(|package| package.name == "rstest-bdd-harness-gpui")
    else {
        panic!("metadata must include the adapter package");
    };

    package.dependencies.clone()
}

#[test]
fn gpui_adapter_has_no_production_dependency_on_the_runtime() {
    let production_edges: Vec<_> = adapter_dependencies()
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
}

#[test]
fn gpui_adapter_enables_the_harness_localization_feature() {
    let Some(harness) = adapter_dependencies().into_iter().find(|dependency| {
        dependency.name == "rstest-bdd-harness" && dependency.kind == DependencyKind::Normal
    }) else {
        panic!("the adapter must declare a normal rstest-bdd-harness dependency");
    };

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
}
