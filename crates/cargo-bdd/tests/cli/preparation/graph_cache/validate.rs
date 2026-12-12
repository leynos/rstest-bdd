//! Validation of the cached fixture graph's evidence.
//!
//! Publication and admission refuse a record whose closure or metadata cannot
//! support the ownership regression: an empty closure, metadata that does not
//! parse or resolve the fixture, an edge without a resolved node, or a closure
//! that is unreachable or omits a package the selected target resolves. The
//! checks live beside the cache so the two call sites cannot drift.

use std::{
    collections::{BTreeMap, BTreeSet},
    str::FromStr as _,
};

use cargo_metadata::{
    Dependency,
    DependencyKind,
    Node,
    NodeDep,
    Package,
    PackageId,
    cargo_platform::{Cfg, Platform},
};
use eyre::Result;

use super::FixtureGraph;

/// Check that the graph carries the evidence admission promises.
///
/// An empty closure names no units, and metadata that does not parse or does
/// not resolve the fixture leaves the ownership regression without its
/// independent evidence. A record is refused wherever it is published or
/// admitted unless both halves name the fixture and its resolved dependency
/// nodes, every edge names a listed package with a resolved node, and the
/// closure covers every package the selected target resolves. Target-gated and
/// optional edges are evaluated against the recorded cfg and the packages'
/// enabled features, so the selected closure matches what the tree query
/// displays rather than the all-target metadata superset.
///
/// # Errors
///
/// Returns the empty-closure refusal, the metadata parse error, the refusals
/// for metadata that lacks the fixture package, a resolved graph, the fixture
/// as the resolve root or a resolved node for it, the unresolved-edge refusal,
/// the cfg parse error, and the refusals for an unreachable or incomplete
/// closure.
pub(super) fn validate(graph: &FixtureGraph) -> Result<()> {
    if graph.closure().is_empty() {
        return Err(eyre::eyre!(
            "the fixture graph closure is empty, so it names no units"
        ));
    }
    let metadata = graph.metadata()?;
    let packages = packages_by_id(&metadata);
    let fixture = metadata
        .packages
        .iter()
        .find(|package| package.name.as_str() == crate::preparation::FIXTURE_PACKAGE)
        .ok_or_else(|| eyre::eyre!("the cached metadata does not contain the fixture package"))?;
    let resolve = metadata
        .resolve
        .as_ref()
        .ok_or_else(|| eyre::eyre!("the cached metadata has no resolved graph"))?;
    if resolve.nodes.is_empty() {
        return Err(eyre::eyre!(
            "the cached metadata has an empty resolved graph"
        ));
    }
    if resolve.root.as_ref() != Some(&fixture.id) {
        return Err(eyre::eyre!(
            "the cached metadata's resolve root is not the fixture package"
        ));
    }
    let nodes = resolved_nodes(resolve);
    ensure_nodes_are_listed(&nodes, &packages)?;
    if !nodes.contains_key(&fixture.id) {
        return Err(eyre::eyre!(
            "the cached metadata's resolve root has no resolved node"
        ));
    }
    let reachable = reachable_ids(&fixture.id, &nodes);
    // The closure is the evidence the declaration is checked against, so
    // every name it holds must be reachable from the fixture through the
    // resolved dependency edges, and it must not omit a package the selected
    // target resolves for the build.
    ensure_closure_is_reachable(graph.closure(), &reachable, &packages)?;
    let cfg = parse_cfg(graph.cfg())?;
    let members: BTreeSet<&PackageId> = metadata.workspace_members.iter().collect();
    let selection = Selection {
        nodes: &nodes,
        packages: &packages,
        members: &members,
        target: graph.target(),
        cfg: &cfg,
    };
    ensure_selected_closure_is_declared(graph.closure(), &fixture.id, &selection)
}

/// The metadata's packages, by package id.
fn packages_by_id(
    metadata: &cargo_metadata::Metadata,
) -> BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Package> {
    metadata
        .packages
        .iter()
        .map(|package| (package.id.clone(), package))
        .collect()
}

/// The resolved graph's nodes, by package id.
fn resolved_nodes(
    resolve: &cargo_metadata::Resolve,
) -> BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node> {
    resolve
        .nodes
        .iter()
        .map(|node| (node.id.clone(), node))
        .collect()
}

/// Refuse a graph that names a package or edge the evidence does not resolve.
///
/// Every node must be a listed package, and every dependency edge must name a
/// listed package with a resolved node. Checking only one of the two would
/// admit a graph whose walk silently stops at an unresolved id.
fn ensure_nodes_are_listed(
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    packages: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Package>,
) -> Result<()> {
    let unlisted = nodes
        .values()
        .flat_map(|node| {
            std::iter::once(&node.id).chain(
                node.dependencies
                    .iter()
                    .chain(node.deps.iter().map(|dependency| &dependency.pkg)),
            )
        })
        .find(|id| !packages.contains_key(*id) || !nodes.contains_key(*id));
    unlisted.map_or_else(
        || Ok(()),
        |id| {
            Err(eyre::eyre!(
                "the cached graph names a package the metadata does not resolve: {id}"
            ))
        },
    )
}

/// Refuse a closure that names a package the resolved graph does not reach.
fn ensure_closure_is_reachable(
    closure: &[String],
    reachable: &BTreeSet<cargo_metadata::PackageId>,
    packages: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Package>,
) -> Result<()> {
    let names: BTreeSet<&str> = reachable
        .iter()
        .filter_map(|id| packages.get(id))
        .map(|package| package.name.as_str())
        .collect();
    closure
        .iter()
        .find(|name| !names.contains(name.as_str()))
        .map_or_else(
            || Ok(()),
            |name| {
                Err(eyre::eyre!(
                    "the cached closure names a package the resolved graph does not reach: {name}"
                ))
            },
        )
}

/// The resolved graph and target selection a walk uses.
struct Selection<'a> {
    /// The resolved graph's nodes, by package id.
    nodes: &'a BTreeMap<PackageId, &'a Node>,
    /// The metadata's packages, by package id.
    packages: &'a BTreeMap<PackageId, &'a Package>,
    /// The workspace members, whose dev-dependencies `cargo tree` includes.
    members: &'a BTreeSet<&'a PackageId>,
    /// The target triple the tree query resolved.
    target: &'a str,
    /// The target's cfg set.
    cfg: &'a [Cfg],
}

/// Refuse a closure that omits a package the selected target resolves.
///
/// `cargo tree` prunes target-gated and optional edges that are not selected,
/// while `cargo metadata` resolves every target and lists optional packages the
/// build graph may not enable. A containment check against the whole metadata
/// graph would therefore reject a valid record; evaluating the recorded target
/// and cfg, and the packages' enabled features, reproduces the selected tree.
fn ensure_selected_closure_is_declared(
    closure: &[String],
    root: &PackageId,
    selection: &Selection,
) -> Result<()> {
    ensure_declared(
        closure,
        selected_ids(root, selection)
            .into_iter()
            .filter_map(|id| selection.packages.get(&id))
            .map(|package| package.name.as_str()),
        "a package the selected target resolves",
    )
}

/// Refuse a closure that omits any of `names`.
fn ensure_declared<'a>(
    closure: &[String],
    names: impl Iterator<Item = &'a str>,
    what: &str,
) -> Result<()> {
    let declared: BTreeSet<&str> = closure.iter().map(String::as_str).collect();
    let missing = names
        .filter(|name| *name != crate::preparation::FIXTURE_PACKAGE)
        .find(|name| !declared.contains(name));
    missing.map_or_else(
        || Ok(()),
        |name| Err(eyre::eyre!("the cached closure omits {what}: {name}")),
    )
}

/// Parse the recorded `rustc --print cfg` lines.
fn parse_cfg(lines: &[String]) -> Result<Vec<Cfg>> {
    lines
        .iter()
        .map(|line| {
            Cfg::from_str(line).map_err(|error| {
                eyre::eyre!("the recorded target cfg `{line}` cannot be parsed: {error}")
            })
        })
        .collect()
}

/// The package ids reachable from `root` through the selected-target edges.
fn selected_ids(root: &PackageId, selection: &Selection) -> BTreeSet<PackageId> {
    walk(root, |id, pending| queue_selected(id, selection, pending))
}

/// Queue `id`'s dependencies the selected target resolves.
fn queue_selected(id: &PackageId, selection: &Selection, pending: &mut Vec<PackageId>) {
    let Some(node) = selection.nodes.get(id) else {
        return;
    };
    let Some(parent) = selection.packages.get(id) else {
        return;
    };
    pending.extend(
        node.deps
            .iter()
            .filter(|dependency| edge_is_selected(parent, node, dependency, selection))
            .map(|dependency| dependency.pkg.clone()),
    );
}

/// Whether one resolved edge belongs to the selected target's build graph.
fn edge_is_selected(
    parent: &Package,
    node: &Node,
    dependency: &NodeDep,
    selection: &Selection,
) -> bool {
    let allow_dev = selection.members.contains(&parent.id);
    dependency.dep_kinds.iter().any(|kind| {
        let selected = target_matches(kind.target.as_ref(), selection.target, selection.cfg);
        let kind_allowed = allow_dev || kind.kind != DependencyKind::Development;
        if !(selected && kind_allowed) {
            return false;
        }
        manifest_dependency(parent, dependency, kind, selection.packages).is_none_or(|manifest| {
            !manifest.optional || feature_activates(parent, node, dependency.name.as_str())
        })
    })
}

/// Whether a platform expression matches the selected target's cfg.
fn target_matches(platform: Option<&Platform>, target: &str, cfg: &[Cfg]) -> bool {
    platform.is_none_or(|platform| platform.matches(target, cfg))
}

/// The manifest dependency entry a resolved kind refers to.
///
/// The kind and target must match so an optional normal edge is not confused
/// with a non-optional dev or target-gated entry for the same package.
fn manifest_dependency<'a>(
    parent: &'a Package,
    dependency: &NodeDep,
    kind: &cargo_metadata::DepKindInfo,
    packages: &BTreeMap<PackageId, &Package>,
) -> Option<&'a Dependency> {
    let child = packages
        .get(&dependency.pkg)
        .map(|package| package.name.as_str());
    let named = |manifest: &&Dependency| {
        child.is_some_and(|child| manifest.name == child)
            || manifest.rename.as_deref() == Some(dependency.name.as_str())
    };
    parent
        .dependencies
        .iter()
        .find(|manifest| {
            named(manifest)
                && manifest.kind == kind.kind
                && manifest.target.as_ref() == kind.target.as_ref()
        })
        .or_else(|| {
            parent
                .dependencies
                .iter()
                .find(|manifest| named(manifest) && manifest.kind == kind.kind)
        })
}

/// Whether the package's enabled features activate `dep_key`.
///
/// `dep:name` and `name/feature` activate an optional dependency;
/// `name?/feature` only forwards a feature when the dependency is already
/// active, so it does not.
fn feature_activates(parent: &Package, node: &Node, dep_key: &str) -> bool {
    let mut pending: Vec<&str> = node.features.iter().map(AsRef::as_ref).collect();
    let mut seen = BTreeSet::new();
    while let Some(feature) = pending.pop() {
        if seen.insert(feature) && activates_dependency(parent, feature, dep_key, &mut pending) {
            return true;
        }
    }
    false
}

/// Whether one enabled feature definition activates `dep_key`.
fn activates_dependency<'a>(
    parent: &'a Package,
    feature: &str,
    dep_key: &str,
    pending: &mut Vec<&'a str>,
) -> bool {
    let Some(items) = parent.features.get(feature) else {
        return false;
    };
    let mut activates = false;
    for item in items {
        if let Some(dependency) = item.strip_prefix("dep:") {
            activates |= dependency == dep_key;
        } else if let Some((base, _)) = item.split_once('/') {
            activates |= !base.ends_with('?') && base == dep_key;
        } else {
            pending.push(item.as_str());
        }
    }
    activates
}

/// The package ids reachable from `root` through the resolved dependency
/// edges.
fn reachable_ids(root: &PackageId, nodes: &BTreeMap<PackageId, &Node>) -> BTreeSet<PackageId> {
    walk(root, |id, pending| push_dependencies(id, nodes, pending))
}

/// Walk the graph from `root`, queuing each newly reached node's neighbours.
fn walk(
    root: &PackageId,
    mut queue: impl FnMut(&PackageId, &mut Vec<PackageId>),
) -> BTreeSet<PackageId> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![root.clone()];
    while let Some(id) = pending.pop() {
        if seen.insert(id.clone()) {
            queue(&id, &mut pending);
        }
    }
    seen
}

/// Queue `id`'s resolved dependency ids for the reachability walk.
fn push_dependencies(
    id: &PackageId,
    nodes: &BTreeMap<PackageId, &Node>,
    pending: &mut Vec<PackageId>,
) {
    if let Some(node) = nodes.get(id) {
        pending.extend(node.dependencies.iter().cloned());
        pending.extend(node.deps.iter().map(|dependency| dependency.pkg.clone()));
    }
}
