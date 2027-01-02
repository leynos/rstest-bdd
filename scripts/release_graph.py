"""Read a resolved Cargo graph and judge only the edges Cargo will build.

``cargo metadata --filter-platform <host>`` records every package a consumer
resolves into ``Cargo.lock``, including target-gated dependencies whose cfg is
false on the build target (the never-active ``cfg(any())`` requirements the
candidate crates ship to constrain resolution) and the platform-specific
packages the target cannot build. The never-active cfg is also filtered here
so a graph read without ``--filter-platform`` cannot count it. Cargo never
compiles those edges, so the floor verdict is computed from the **active**
normal and build edges reachable from a named root, where an optional
dependency is active only when an enabled feature's definition expands to one
of its ``dep:name``, ``crate/feature`` or ``crate?/feature`` items.
Development edges are never active. The whole resolved graph is kept in the
report for diagnostics.
"""

import dataclasses as dc
import typing as typ
from itertools import starmap

from release_features import DependencySpec, optional_dependency_active

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

#: Source prefixes that identify crates.io packages.
CRATES_IO_SOURCES = (
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
)

#: The target cfg the candidate crates use for never-active requirements.
NEVER_ACTIVE_CFG = "cfg(any())"

#: Resolution kinds that contribute edges to a normal build.
_BUILD_KINDS = (None, "build")


def _is_active_kind(kind: str | None, cfg: str | None) -> bool:
    """Return whether *kind* builds under *cfg* for a normal build.

    Returns
    -------
    bool
        ``True`` for a normal or build edge whose cfg is not never-active.
    """
    return kind in _BUILD_KINDS and cfg != NEVER_ACTIVE_CFG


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
    dependencies:
        Every dependency declaration grouped by its manifest key; a key can
        name more than one declaration.
    features:
        Feature definitions from the package's manifest.
    """

    identity: str
    name: str
    version: str
    rust_version: str | None
    source: str | None
    manifest_path: Path | None
    dependencies: cabc.Mapping[str, tuple[DependencySpec, ...]] = dc.field(
        default_factory=dict
    )
    features: cabc.Mapping[str, tuple[str, ...]] = dc.field(default_factory=dict)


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
        Dependency key as it appears in the depending package's manifest.
    """

    target: str
    kinds: tuple[tuple[str | None, str | None], ...]
    name: str = ""

    def active_for(
        self,
        package: ResolvedPackage,
        features: cabc.Sequence[str],
        packages: cabc.Mapping[str, ResolvedPackage] | None = None,
    ) -> bool:
        """Whether *package* builds this edge with *features* enabled.

        Parameters
        ----------
        package:
            The depending package.
        features:
            Feature names enabled on the depending node.
        packages:
            The resolved packages, used to identify the real package a
            renamed dependency edge names.

        Returns
        -------
        bool
            Whether the edge is compiled for the enabled features: a normal or
            build edge that is not a never-active cfg and whose optional
            declaration is enabled by a feature definition. Only declarations
            of an active dependency kind and target participate, so a required
            dev declaration cannot make an inactive optional normal edge
            appear active.
        """
        active_kinds = _active_kinds(self.kinds)
        if not active_kinds:
            return False
        declarations = _active_declarations(self, package, packages, active_kinds)
        if not declarations or any(not d.optional for d in declarations):
            return True
        return any(
            optional_dependency_active(package.features, d.key, features)
            for d in declarations
        )

    @property
    def is_active(self) -> bool:
        """Whether the edge has a normal or build kind that is not never-active.

        Development edges are excluded; optional declarations without an
        enabled feature are filtered by :meth:`active_for`.
        """
        return any(starmap(_is_active_kind, self.kinds))


def _active_kinds(
    kinds: tuple[tuple[str | None, str | None], ...],
) -> list[tuple[str | None, str | None]]:
    """Return the edge's active normal/build kinds and their cfgs.

    Returns
    -------
    list[tuple[str | None, str | None]]
        The kinds that build on this target, excluding never-active cfgs.
    """
    return [(kind, cfg) for kind, cfg in kinds if _is_active_kind(kind, cfg)]


def _active_declarations(
    edge: ResolvedEdge,
    package: ResolvedPackage,
    packages: cabc.Mapping[str, ResolvedPackage] | None,
    active_kinds: cabc.Sequence[tuple[str | None, str | None]],
) -> tuple[DependencySpec, ...]:
    """Return the declarations matching *edge*'s active kinds and targets.

    Returns
    -------
    tuple[DependencySpec, ...]
        The matching declarations.
    """
    return tuple(
        declaration
        for declaration in _declarations_for(edge, package, packages)
        if (declaration.kind, declaration.target) in active_kinds
    )


def _declarations_for(
    edge: ResolvedEdge,
    package: ResolvedPackage,
    packages: cabc.Mapping[str, ResolvedPackage] | None,
) -> tuple[DependencySpec, ...]:
    """Return every dependency declaration *edge* could have been resolved from.

    A renamed dependency is named in the resolve node by its manifest key with
    ``-`` replaced by ``_`` for hyphenated names, while the package's feature
    items keep the manifest spelling. Lookups therefore try the edge name,
    then the hyphen-normalized key, and finally every declaration naming the
    resolved target package.

    Returns
    -------
    tuple[DependencySpec, ...]
        Matching declarations; empty when the edge is a plain required
        dependency with no matching key.
    """
    edge_norm = edge.name.replace("-", "_")
    target_name = _target_name(edge, packages)
    matches: list[DependencySpec] = []
    for key, declarations in package.dependencies.items():
        if key.replace("-", "_") != edge_norm:
            continue
        matches.extend(_named_for_target(declarations, target_name))
    return tuple(matches)


def _target_name(
    edge: ResolvedEdge, packages: cabc.Mapping[str, ResolvedPackage] | None
) -> str | None:
    """Return the real package name *edge* resolves to, when known."""
    if packages is None or edge.target not in packages:
        return None
    return packages[edge.target].name


def _named_for_target(
    declarations: tuple[DependencySpec, ...], target_name: str | None
) -> list[DependencySpec]:
    """Return declarations whose package name matches *target_name*."""
    if target_name is None:
        return list(declarations)
    return [d for d in declarations if d.name == target_name]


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

    def _active_targets(self, identity: str) -> list[str]:
        """Return targets reachable from *identity* over one active edge."""
        node = self.nodes.get(identity)
        package = self.packages.get(identity)
        if node is None or package is None:
            return []
        return [
            edge.target
            for edge in node.edges
            if edge.active_for(package, node.features, self.packages)
        ]

    def _first_parents(self, root: str) -> dict[str, str | None]:
        """Return breadth-first parents over active edges from *root*."""
        parents: dict[str, str | None] = {root: None}
        queue = [root]
        while queue:
            current = queue.pop(0)
            for target in self._active_targets(current):
                if target not in parents:
                    parents[target] = current
                    queue.append(target)
        return parents

    def active_reachable(self, root: str | None = None) -> set[str]:
        """Return identifiers reachable from *root* over active edges.

        Parameters
        ----------
        root:
            Start identifier; defaults to the graph root.

        Returns
        -------
        set[str]
            Every reachable package identifier, including *root*.
        """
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
            for identity in self._named_identities(parents, target_name)
        ]

    def _named_identities(
        self, parents: cabc.Mapping[str, str | None], target_name: str
    ) -> list[str]:
        """Return reachable identifiers whose package name is *target_name*."""
        matches: list[str] = []
        for identity in parents:
            package = self.packages.get(identity)
            if package is not None and package.name == target_name:
                matches.append(identity)
        return matches

    def _chain(self, parents: cabc.Mapping[str, str | None], target: str) -> list[str]:
        """Return the ``name version`` chain from the root to *target*."""
        chain = [target]
        while (parent := parents.get(chain[-1])) is not None:
            chain.append(parent)
        packages = (self.packages[i] for i in reversed(chain))
        return [f"{p.name} {p.version}" for p in packages]
