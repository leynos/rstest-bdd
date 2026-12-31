"""Read a resolved Cargo graph and judge only the edges Cargo will build.

``cargo metadata`` records every package it resolved into ``Cargo.lock``,
including optional dependencies no enabled feature selects (for example
``flate2`` -> ``sirocco`` inside the GPUI graph) and target-gated
dependencies whose cfg is false (the never-active ``cfg(any())`` requirements
the candidate crates ship to constrain resolution). Cargo never compiles
those edges, so the floor verdict is computed from the **active** normal and
build edges reachable from a named root, while the whole resolved graph is
kept in the report for diagnostics.
"""

import dataclasses as dc
import json
import typing as typ
from pathlib import Path

from release_command import ReleaseGateError

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: A JSON object decoded from ``cargo metadata``.
type Json = dict[str, typ.Any]

#: Source prefixes that identify crates.io packages.
CRATES_IO_SOURCES = (
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
)

#: The target cfg the candidate crates use for never-active requirements.
NEVER_ACTIVE_CFG = "cfg(any())"


@dc.dataclass(frozen=True, slots=True)
class ResolvedPackage:
    """One resolved package from ``cargo metadata``.

    Attributes
    ----------
    identity:
        Cargo's package identifier.
    name:
        Package name.
    version:
        Resolved version.
    rust_version:
        Declared ``rust-version``, if any.
    source:
        Resolved source, or ``None`` for a path package.
    manifest_path:
        Where the manifest was read from.
    optional_dependencies:
        Dependency names the package declares optional (``dep:`` names).
    """

    identity: str
    name: str
    version: str
    rust_version: str | None
    source: str | None
    manifest_path: Path | None
    optional_dependencies: frozenset[str] = frozenset()


@dc.dataclass(frozen=True, slots=True)
class ResolvedEdge:
    """One edge in the resolved graph.

    Attributes
    ----------
    target:
        Identifier of the package depended on.
    kinds:
        ``(kind, target_cfg)`` pairs; ``kind`` is ``None`` for normal builds
        and ``"dev"``/``"build"`` otherwise.
    name:
        Dependency name as it appears in the depending package's manifest.
    """

    target: str
    kinds: tuple[tuple[str | None, str | None], ...]
    name: str = ""

    def active_for(
        self, package: ResolvedPackage, features: cabc.Sequence[str]
    ) -> bool:
        """Whether *package* builds this edge with *features* enabled.

        ``cargo metadata`` lists an optional dependency on the node whenever
        it was resolved into the lockfile, even when no enabled feature
        activates it (a feature such as ``runtime_detection`` that only
        enables a weak ``sirocco?/std`` reference keeps the entry but Cargo
        never compiles it). An edge to an optional dependency is active only
        when its feature is enabled.

        Returns
        -------
        bool
            Whether the edge is compiled for the enabled features.
        """
        if not self.is_active:
            return False
        if self.name in package.optional_dependencies:
            return f"dep:{self.name}" in features
        return True

    @property
    def is_active(self) -> bool:
        """Whether the edge has a non-dev, non-never-active kind.

        Optional dependencies without an enabled feature are filtered by
        :meth:`active_for`; the remaining exclusions here are development
        edges and a target cfg that can never be true.
        """
        return any(kind is None and cfg != NEVER_ACTIVE_CFG for kind, cfg in self.kinds)


@dc.dataclass(frozen=True, slots=True)
class ResolvedNode:
    """One package's resolve entry.

    Attributes
    ----------
    identity:
        Package identifier.
    features:
        Enabled feature names.
    edges:
        Resolved dependency edges.
    """

    identity: str
    features: tuple[str, ...]
    edges: tuple[ResolvedEdge, ...]


@dc.dataclass(frozen=True, slots=True)
class CargoGraph:
    """A resolved dependency graph as ``cargo metadata`` reports it.

    Attributes
    ----------
    root:
        Identifier of the root package.
    packages:
        Every resolved package by identifier.
    nodes:
        Every resolved node by identifier.
    """

    root: str
    packages: cabc.Mapping[str, ResolvedPackage]
    nodes: cabc.Mapping[str, ResolvedNode]

    def _first_parents(self, root: str) -> dict[str, str | None]:
        """Return breadth-first parents over active edges from *root*."""
        parents: dict[str, str | None] = {root: None}
        queue = [root]
        while queue:
            current = queue.pop(0)
            node = self.nodes.get(current)
            package = self.packages.get(current)
            if node is None or package is None:
                continue
            for edge in node.edges:
                if (
                    edge.active_for(package, node.features)
                    and edge.target not in parents
                ):
                    parents[edge.target] = current
                    queue.append(edge.target)
        return parents

    def active_reachable(self, root: str | None = None) -> set[str]:
        """Return identifiers reachable from *root* over active edges."""
        return set(self._first_parents(root or self.root))

    def active_paths(
        self, target_name: str, root: str | None = None
    ) -> list[list[str]]:
        """Return shortest active chains from *root* to libraries named *target_name*.

        Parameters
        ----------
        target_name:
            Package name to find.
        root:
            Start identifier; defaults to the graph root.

        Returns
        -------
        list[list[str]]
            One ``name version`` chain per matching target; empty when the
            package is unreachable over active edges.
        """
        parents = self._first_parents(root or self.root)
        return [
            self._chain(parents, identity)
            for identity in parents
            if (pkg := self.packages.get(identity)) is not None
            and pkg.name == target_name
        ]

    def _chain(self, parents: cabc.Mapping[str, str | None], target: str) -> list[str]:
        """Return the ``name version`` chain from the root to *target*."""
        chain = [target]
        while (parent := parents.get(chain[-1])) is not None:
            chain.append(parent)
        packages = (self.packages[i] for i in reversed(chain))
        return [f"{p.name} {p.version}" for p in packages]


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

    Raises
    ------
    ReleaseGateError
        If the JSON names no resolvable root.
    """
    try:
        raw: Json = json.loads(output)
    except json.JSONDecodeError as error:
        message = f"cargo metadata output is not JSON: {error}"
        raise ReleaseGateError(message) from error
    resolve = raw.get("resolve")
    if not isinstance(resolve, dict):
        message = "cargo metadata output has no resolved graph"
        raise ReleaseGateError(message)
    packages = {entry["id"]: _package(entry) for entry in raw.get("packages", [])}
    nodes = {entry["id"]: _node(entry) for entry in resolve.get("nodes", [])}
    root = resolve.get("root")
    if not root and root_name is not None:
        matches = [i for i, p in packages.items() if p.name == root_name]
        if len(matches) == 1:
            root = matches[0]
    if not root:
        message = "cargo metadata output names no root package"
        raise ReleaseGateError(message)
    return CargoGraph(root=root, packages=packages, nodes=nodes)


def _package(entry: Json) -> ResolvedPackage:
    """Read one package entry of ``cargo metadata``."""
    manifest = entry.get("manifest_path")
    optional = frozenset(
        dep["name"]
        for dep in entry.get("dependencies", [])
        if isinstance(dep, dict)
        and dep.get("optional")
        and isinstance(dep.get("name"), str)
    )
    return ResolvedPackage(
        identity=entry["id"],
        name=entry["name"],
        version=entry["version"],
        rust_version=entry.get("rust_version"),
        source=entry.get("source"),
        manifest_path=Path(manifest) if isinstance(manifest, str) else None,
        optional_dependencies=optional,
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
    """Return the exact release toolchain for a declared floor."""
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
