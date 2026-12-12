//! Validation of the cached fixture graph's evidence.
//!
//! Publication and admission refuse a record whose closure or metadata cannot
//! support the ownership regression: an empty closure, metadata that does not
//! parse or resolve the fixture, an edge without a resolved node, or a closure
//! that is unreachable or incomplete. The checks live beside the cache so the
//! two call sites cannot drift.

use std::collections::{BTreeMap, BTreeSet};

use eyre::Result;

use super::FixtureGraph;

/// Check that the graph carries the evidence admission promises.
///
/// An empty closure names no units, and metadata that does not parse or does
/// not resolve the fixture leaves the ownership regression without its
/// independent evidence. A record is refused wherever it is published or
/// admitted unless both halves name the fixture and its resolved dependency
/// nodes, every edge names a listed package with a resolved node, and the
/// closure covers every locally sourced package those edges reach.
///
/// # Errors
///
/// Returns the empty-closure refusal, the metadata parse error, the refusals
/// for metadata that lacks the fixture package, a resolved graph, the fixture
/// as the resolve root or a resolved node for it, the unresolved-edge refusal,
/// and the refusals for an unreachable or incomplete closure.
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
    // resolved dependency edges, and it must not omit a locally sourced
    // package those edges reach.
    ensure_closure_is_reachable(graph.closure(), &reachable, &packages)?;
    ensure_closure_is_complete(graph.closure(), &reachable, &packages)?;
    ensure_unconditional_dependencies_are_declared(graph.closure(), &fixture.id, &nodes, &packages)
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

/// Refuse a closure that omits a locally sourced package the graph reaches.
///
/// Registry packages are target-sensitive: `cargo tree` filters them by the
/// host or selected target while `cargo metadata` resolves every target
/// configuration, so the resolved graph is a superset there. Locally sourced
/// packages are path or workspace crates the build compiles for this target,
/// so a closure that omits one leaves units outside the declaration the timed
/// gate vouches for.
fn ensure_closure_is_complete(
    closure: &[String],
    reachable: &BTreeSet<cargo_metadata::PackageId>,
    packages: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Package>,
) -> Result<()> {
    ensure_declared(
        closure,
        reachable
            .iter()
            .filter_map(|id| packages.get(id))
            .filter(|package| package.source.is_none())
            .map(|package| package.name.as_str()),
        "a locally sourced package the resolved graph reaches",
    )
}

/// Refuse a closure that omits an unconditionally resolved dependency.
///
/// An edge is unconditional when its resolved `dep_kinds` carries no target
/// filter and the manifest dependency is not optional. Such a package is
/// compiled on every target, so it must be declared. Target-gated and optional
/// edges are not required here: Cargo's metadata resolve includes optional
/// packages the build graph may not enable, and target filtering belongs to the
/// tree query rather than this metadata view.
fn ensure_unconditional_dependencies_are_declared(
    closure: &[String],
    root: &cargo_metadata::PackageId,
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    packages: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Package>,
) -> Result<()> {
    ensure_declared(
        closure,
        unconditional_ids(root, nodes, packages)
            .into_iter()
            .filter_map(|id| packages.get(&id))
            .map(|package| package.name.as_str()),
        "a dependency the metadata resolves unconditionally",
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

/// The package ids reachable from `root` through the resolved dependency
/// edges.
fn reachable_ids(
    root: &cargo_metadata::PackageId,
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
) -> BTreeSet<cargo_metadata::PackageId> {
    walk(root, |id, pending| push_dependencies(id, nodes, pending))
}

/// The package ids reachable from `root` through unconditional edges.
fn unconditional_ids(
    root: &cargo_metadata::PackageId,
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    packages: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Package>,
) -> BTreeSet<cargo_metadata::PackageId> {
    walk(root, |id, pending| {
        queue_unconditional(id, nodes, packages, pending);
    })
}

/// Walk the graph from `root`, queuing each newly reached node's neighbours.
fn walk(
    root: &cargo_metadata::PackageId,
    mut queue: impl FnMut(&cargo_metadata::PackageId, &mut Vec<cargo_metadata::PackageId>),
) -> BTreeSet<cargo_metadata::PackageId> {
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
    id: &cargo_metadata::PackageId,
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    pending: &mut Vec<cargo_metadata::PackageId>,
) {
    if let Some(node) = nodes.get(id) {
        pending.extend(node.dependencies.iter().cloned());
        pending.extend(node.deps.iter().map(|dependency| dependency.pkg.clone()));
    }
}

/// Queue `id`'s unconditional, non-optional dependency ids.
fn queue_unconditional(
    id: &cargo_metadata::PackageId,
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    packages: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Package>,
    pending: &mut Vec<cargo_metadata::PackageId>,
) {
    let Some(node) = nodes.get(id) else {
        return;
    };
    let Some(parent) = packages.get(id) else {
        return;
    };
    pending.extend(node.deps.iter().filter_map(|dependency| {
        let unconditional = dependency
            .dep_kinds
            .iter()
            .any(|kind| kind.target.is_none());
        let active = parent.dependencies.iter().any(|manifest| {
            let names_child = packages
                .get(&dependency.pkg)
                .is_some_and(|child| child.name == manifest.name);
            let names_alias = manifest.rename.as_deref() == Some(dependency.name.as_str());
            (names_child || names_alias) && !manifest.optional
        });
        (unconditional && active).then(|| dependency.pkg.clone())
    }));
}
