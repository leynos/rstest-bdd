//! Contract that the GPUI adapter has no production edge to the runtime crate.
//!
//! The adapter needs the runtime's panic renderer, which would pull the facade
//! and its procedural macros into every GPUI user's build. The harness owns that
//! renderer instead, so this test pins the resulting graph: `rstest-bdd` may be
//! a development dependency, because generated test bodies name runtime items,
//! but it must never be a normal or build dependency.

use cargo_metadata::{Dependency, DependencyKind, MetadataCommand};

/// The adapter's declared dependencies, read without resolving the graph.
///
/// `--no-deps` keeps this check independent of the package cache and of any
/// sibling build, so the test is safe to run inside Nextest's parallel suite.
fn adapter_dependencies() -> Vec<Dependency> {
    let Ok(metadata) = MetadataCommand::new()
        .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .no_deps()
        .exec()
    else {
        panic!("cargo metadata must read the adapter manifest");
    };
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
        "rstest-bdd-harness-gpui must keep rstest-bdd as a development-only \
         dependency; found production edges: {production_edges:?}",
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
        "the panic renderer and its catalogue are gated by the harness \
         localization feature; enabled features: {:?}",
        harness.features,
    );
}
