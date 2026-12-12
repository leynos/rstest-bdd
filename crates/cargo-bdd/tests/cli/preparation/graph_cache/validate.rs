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

use cargo_metadata::{Node, PackageId, cargo_platform::Cfg};
use eyre::Result;

use self::closure::{ResolvedTarget, Selection, ensure_selected_closure_is_declared};
use super::FixtureGraph;

#[path = "validate/closure.rs"]
mod closure;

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
    if graph.targets().is_empty() {
        return Err(eyre::eyre!("the cached graph records no target selection"));
    }
    let nodes = resolved_nodes(resolve);
    ensure_nodes_are_listed(&nodes, &packages)?;
    ensure_dependency_lists_agree(&nodes)?;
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
    let targets: Vec<ResolvedTarget<'_>> = graph
        .targets()
        .iter()
        .map(|target| {
            Ok(ResolvedTarget {
                name: target.name.as_str(),
                cfg: parse_cfg(&target.cfg)?,
            })
        })
        .collect::<Result<_>>()?;
    let host_cfg = parse_cfg(graph.host_cfg())?;
    let members: BTreeSet<&PackageId> = metadata.workspace_members.iter().collect();
    let selection = Selection {
        nodes: &nodes,
        packages: &packages,
        members: &members,
        targets: &targets,
        host: graph.host(),
        host_cfg: &host_cfg,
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

/// Refuse a graph whose legacy and resolved dependency lists disagree.
///
/// Cargo writes both lists from the same edges, and the selected walk reads
/// only `deps`; a node that keeps an id in one list but not the other could
/// hide a package from the walk while reachability still finds it.
fn ensure_dependency_lists_agree(
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
) -> Result<()> {
    for node in nodes.values() {
        let declared: BTreeSet<&cargo_metadata::PackageId> = node.dependencies.iter().collect();
        let resolved: BTreeSet<&cargo_metadata::PackageId> =
            node.deps.iter().map(|dependency| &dependency.pkg).collect();
        if declared != resolved {
            return Err(eyre::eyre!(
                "the cached graph's node {} has dependency lists that disagree",
                node.id
            ));
        }
    }
    Ok(())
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
