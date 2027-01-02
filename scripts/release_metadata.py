"""Parse ``cargo metadata`` output and judge active package floors.

``cargo metadata --format-version 1`` produces the JSON document this module
reads into a :class:`~release_graph.CargoGraph`. It also compares each active
package's declared ``rust-version`` against a consumer's floor and converts
floor names to exact toolchain versions.
"""

import json
import typing as typ
from pathlib import Path

from release_command import ReleaseGateError
from release_features import DependencySpec
from release_graph import CargoGraph, ResolvedEdge, ResolvedNode, ResolvedPackage

#: A JSON object decoded from ``cargo metadata``.
type Json = dict[str, typ.Any]


def parse_metadata(output: str, root_name: str | None = None) -> CargoGraph:
    """Read a ``cargo metadata --format-version 1`` document.

    Parameters
    ----------
    output:
        Standard output of ``cargo metadata``.
    root_name:
        Package whose node is the graph root, for a virtual workspace whose
        ``resolve.root`` is null.

    Returns
    -------
    CargoGraph
        The parsed graph.
    """
    raw = _json_document(output)
    resolve = _resolved_graph(raw)
    packages = {entry["id"]: _package(entry) for entry in raw.get("packages", [])}
    nodes = {entry["id"]: _node(entry) for entry in resolve.get("nodes", [])}
    root = _resolve_root(resolve, packages, root_name)
    return CargoGraph(root=root, packages=packages, nodes=nodes)


def _json_document(output: str) -> Json:
    """Decode *output* as the JSON document ``cargo metadata`` prints."""
    try:
        raw: Json = json.loads(output)
    except json.JSONDecodeError as error:
        message = f"cargo metadata output is not JSON: {error}"
        raise ReleaseGateError(message) from error
    return raw


def _resolved_graph(raw: Json) -> Json:
    """Return the document's ``resolve`` object, or refuse a missing one."""
    resolve = raw.get("resolve")
    if not isinstance(resolve, dict):
        message = "cargo metadata output has no resolved graph"
        raise ReleaseGateError(message)
    return resolve


def _resolve_root(
    resolve: Json,
    packages: dict[str, ResolvedPackage],
    root_name: str | None,
) -> str:
    """Return the graph root, falling back to a unique named package."""
    root = resolve.get("root")
    if root:
        return str(root)
    if root_name is not None:
        matches = [identity for identity, p in packages.items() if p.name == root_name]
        if len(matches) == 1:
            return matches[0]
    message = "cargo metadata output names no root package"
    raise ReleaseGateError(message)


def _dependencies(entry: Json) -> dict[str, tuple[DependencySpec, ...]]:
    """Read a package's dependency declarations grouped by manifest key.

    Cargo allows one key to name several declarations, such as a required
    dependency and an optional never-active target requirement with the same
    key. Keeping every declaration means a required edge is never hidden by a
    later optional declaration for the same key.

    Returns
    -------
    dict[str, tuple[DependencySpec, ...]]
        Declarations grouped by manifest key, in manifest order.
    """
    grouped: dict[str, list[DependencySpec]] = {}
    for dep in entry.get("dependencies", []):
        if not isinstance(dep, dict) or not isinstance(dep.get("name"), str):
            continue
        rename = dep.get("rename")
        target = dep.get("target")
        kind = dep.get("kind")
        declaration = DependencySpec(
            name=str(dep["name"]),
            rename=str(rename) if isinstance(rename, str) else None,
            optional=bool(dep.get("optional", False)),
            target=str(target) if isinstance(target, str) else None,
            kind=str(kind) if isinstance(kind, str) else None,
        )
        grouped.setdefault(declaration.key, []).append(declaration)
    return {key: tuple(specs) for key, specs in grouped.items()}


def _features(entry: Json) -> dict[str, tuple[str, ...]]:
    """Read a package's feature table as tuples of items."""
    table = entry.get("features")
    if not isinstance(table, dict):
        return {}
    return {
        str(name): tuple(str(item) for item in items)
        for name, items in table.items()
        if isinstance(items, list)
    }


def _package(entry: Json) -> ResolvedPackage:
    """Read one package entry of ``cargo metadata``."""
    manifest = entry.get("manifest_path")
    return ResolvedPackage(
        identity=entry["id"],
        name=entry["name"],
        version=entry["version"],
        rust_version=entry.get("rust_version"),
        source=entry.get("source"),
        manifest_path=Path(manifest) if isinstance(manifest, str) else None,
        dependencies=_dependencies(entry),
        features=_features(entry),
    )


def _node(entry: Json) -> ResolvedNode:
    """Read one node entry of ``cargo metadata``."""
    edges = tuple(
        ResolvedEdge(
            target=dep["pkg"],
            kinds=tuple(
                (kind.get("kind"), kind.get("target"))
                for kind in dep.get("dep_kinds", [])
            ),
            name=str(dep.get("name", "")),
        )
        for dep in entry.get("deps", [])
    )
    return ResolvedNode(
        identity=entry["id"],
        features=tuple(entry.get("features", [])),
        edges=edges,
    )


def version_tuple(version: str) -> tuple[int, int, int]:
    """Return a dotted version as a comparable triple.

    Parameters
    ----------
    version:
        A version such as ``"1.88"`` or ``"1.88.0"``.

    Returns
    -------
    tuple[int, int, int]
        Major, minor and patch; missing parts are zero.

    Raises
    ------
    ReleaseGateError
        If a component is not numeric.
    """
    core = version.split("-", 1)[0].split("+", 1)[0]
    parts = [*core.split("."), "0", "0"][:3]
    try:
        major, minor, patch = (int(part) for part in parts)
    except ValueError as error:
        message = f"version {version!r} is not numeric"
        raise ReleaseGateError(message) from error
    return major, minor, patch


def exact_toolchain(floor: str) -> str:
    """Return the exact release toolchain for a declared floor.

    Parameters
    ----------
    floor:
        A version such as ``"1.88"`` or ``"1.88.0"``.

    Returns
    -------
    str
        The three-component release name such as ``"1.88.0"``.
    """
    return ".".join(str(part) for part in version_tuple(floor))


def too_new_active(
    graph: CargoGraph, floor: str, root: str | None = None
) -> list[Json]:
    """Return active packages whose declared floor exceeds *floor*.

    Parameters
    ----------
    graph:
        The resolved graph.
    floor:
        The consumer's declared ``rust-version``.
    root:
        Start identifier, defaulting to the graph root.

    Returns
    -------
    list[Json]
        Name, version, declared floor and shortest active path per offender.
    """
    start = root or graph.root
    limit = version_tuple(floor)
    parents = graph._first_parents(start)
    offenders: list[Json] = []
    for identity in sorted(parents):
        package = graph.packages.get(identity)
        if package is None or identity == start:
            continue
        declared = package.rust_version
        if declared and version_tuple(declared) > limit:
            offenders.append({
                "name": package.name,
                "version": package.version,
                "rust_version": declared,
                "path": graph._chain(parents, identity),
            })
    return offenders
