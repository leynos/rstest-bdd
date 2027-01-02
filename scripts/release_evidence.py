"""Render a resolved Cargo graph as the report's diagnostic evidence.

The report keeps every resolved package, including inactive optional and dev
dependencies, and every edge with its dependency kinds, target cfg and whether
it was active for the recorded features. Keeping the renderer beside the graph
model rather than in the verdict keeps both modules small and lets the verdict
attach one evidence document per result.
"""

import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from release_graph import (
        CargoGraph,
        ResolvedEdge,
        ResolvedNode,
        ResolvedPackage,
    )


def _package_evidence(package: ResolvedPackage) -> dict[str, object]:
    """Return the recorded fields of one resolved package.

    Returns
    -------
    dict[str, object]
        The package's identity, version, floor and source.
    """
    return {
        "id": package.identity,
        "name": package.name,
        "version": package.version,
        "rust_version": package.rust_version,
        "source": package.source,
    }


def _edge_evidence(
    edge: ResolvedEdge,
    package: ResolvedPackage | None,
    features: tuple[str, ...],
    packages: cabc.Mapping[str, ResolvedPackage],
) -> dict[str, object]:
    """Return one resolved edge, including its dependency kinds.

    Returns
    -------
    dict[str, object]
        The edge name, target identifier, declared kinds with their cfg, and
        whether the edge was active for the node's enabled features.
    """
    return {
        "name": edge.name,
        "target": edge.target,
        "kinds": [{"kind": kind, "target": cfg} for kind, cfg in edge.kinds],
        "active": edge.active_for(package, features, packages)
        if package is not None
        else False,
    }


def _node_evidence(
    node: ResolvedNode,
    packages: cabc.Mapping[str, ResolvedPackage],
) -> dict[str, object]:
    """Return one resolve node with its features and complete edge list.

    Returns
    -------
    dict[str, object]
        The node identifier, enabled features and edges.
    """
    package = packages.get(node.identity)
    return {
        "id": node.identity,
        "features": list(node.features),
        "edges": [
            _edge_evidence(edge, package, node.features, packages)
            for edge in node.edges
        ],
    }


def graph_evidence(graph: CargoGraph) -> dict[str, object]:
    """Return the complete resolved graph and its edges for the report.

    Parameters
    ----------
    graph:
        The resolved graph.

    Returns
    -------
    dict[str, object]
        Root identifier, packages and nodes with complete edge records.
    """
    return {
        "root": graph.root,
        "packages": [
            _package_evidence(package)
            for package in sorted(
                graph.packages.values(),
                key=lambda package: (package.name, package.version, package.identity),
            )
        ],
        "nodes": [
            _node_evidence(node, graph.packages)
            for node in sorted(graph.nodes.values(), key=lambda node: node.identity)
        ],
    }
