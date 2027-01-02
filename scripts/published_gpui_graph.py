#!/usr/bin/env python3
"""Inspect the published GPUI component consumer graph.

The published end-to-end fixture resolves the staged 0.7.0 harness beside
`gpui-component` 1.0.0 under its optional `component-compat` feature, with the
fixture lockfile pinned to that 1.0.0 baseline. This module owns the pure graph
query over `cargo metadata` output: it requires a single crates.io GPUI 0.3.x
node with `test-support` and no `stacker` feature, reached by the fixture, the
harness, and the component, requires the component to resolve to the 1.0.0
baseline, and rejects the legacy `stacksafe` and `proc-macro-error2` chain. It
performs no I/O; the callers run the locked offline metadata command and pass
the parsed JSON here.
"""

import collections.abc as cabc
import typing as typ

CRATES_IO_SOURCE = "registry+https://github.com/rust-lang/crates.io-index"
COMPONENT_BASELINE_VERSION = "1.0.0"
FORBIDDEN_CHAIN = (
    "stacker",
    "stacksafe",
    "stacksafe-macro",
    "proc-macro-error2",
    "proc-macro-error-attr2",
)


class DependencyRecord(typ.TypedDict):
    """One resolved dependency edge between two packages."""

    pkg: str


class ResolveNode(typ.TypedDict, total=False):
    """One node of the `resolve` graph."""

    id: str
    deps: list[DependencyRecord]
    features: list[str]


class ResolveRecord(typ.TypedDict):
    """The `resolve` object of a `cargo metadata` document."""

    nodes: list[ResolveNode]


class PackageRecord(typ.TypedDict, total=False):
    """One package entry of a `cargo metadata` document."""

    id: str
    name: str
    version: str
    source: str | None


type Metadata = cabc.Mapping[str, object]
type Package = cabc.Mapping[str, object]
type PackagesByName = dict[str, list[Package]]


def package_label(package: Package) -> str:
    """
    Render one metadata package as name, version, and source.

    Parameters
    ----------
    package : collections.abc.Mapping of str to object
        One package entry from a `cargo metadata` document.

    Returns
    -------
    str
        The name, version, and source separated by spaces, used in violation
        messages.
    """
    return f"{package.get('name')} {package.get('version')} {package.get('source')}"


def _deps_of(node: ResolveNode) -> list[str]:
    """Return the package identifiers *node* depends on."""
    deps = node.get("deps", [])
    return [str(dep["pkg"]) for dep in deps if isinstance(dep, dict) and "pkg" in dep]


def _resolve_nodes(metadata: Metadata) -> list[ResolveNode]:
    """Return the resolve nodes, ignoring malformed entries."""
    resolve = metadata.get("resolve")
    if not isinstance(resolve, dict):
        return []
    nodes = typ.cast("ResolveRecord", resolve).get("nodes")
    if not isinstance(nodes, list):
        return []
    return [node for node in nodes if isinstance(node, dict)]


def _reachable_packages(by_id: cabc.Mapping[str, ResolveNode], start: str) -> set[str]:
    """Return every package identifier reachable from *start* in the graph."""
    visited: set[str] = set()
    pending = [start]
    while pending:
        current = pending.pop()
        if current in visited:
            continue
        visited.add(current)
        pending.extend(_deps_of(by_id.get(current, {})))
    return visited


def _reaches(metadata: Metadata, package_id: str, target_id: str) -> bool:
    """
    Return whether *package_id* reaches *target_id* in the resolve graph.

    Parameters
    ----------
    metadata : collections.abc.Mapping of str to object
        The parsed `cargo metadata` document.
    package_id : str
        The package identifier to start the walk from.
    target_id : str
        The package identifier to look for.

    Returns
    -------
    bool
        True when a dependency path connects *package_id* to *target_id*.
    """
    by_id: dict[str, ResolveNode] = {}
    for node in _resolve_nodes(metadata):
        node_id = node.get("id")
        if node_id is not None:
            by_id[str(node_id)] = node
    return target_id in _reachable_packages(by_id, package_id)


def _packages_by_name(packages: cabc.Iterable[Package]) -> PackagesByName:
    """Index metadata packages by their name."""
    by_name: PackagesByName = {}
    for package in packages:
        by_name.setdefault(str(package.get("name")), []).append(package)
    return by_name


def _legacy_chain_violations(by_name: PackagesByName) -> list[str]:
    """Report any forbidden legacy stack macros present in the graph."""
    violations: list[str] = []
    for forbidden in FORBIDDEN_CHAIN:
        found = by_name.get(forbidden, [])
        if found:
            labels = ", ".join(package_label(package) for package in found)
            violations.append(f"forbidden dependency `{forbidden}` present: {labels}")
    return violations


def _single_required_package(
    by_name: PackagesByName,
    name: str,
    violations: list[str],
) -> Package | None:
    """Return the sole package named *name*, or record a violation."""
    found = by_name.get(name, [])
    if len(found) != 1:
        labels = ", ".join(package_label(package) for package in found) or "none"
        violations.append(f"expected one `{name}` package, found: {labels}")
        return None
    return found[0]


def _resolve_node(metadata: Metadata, package: Package) -> ResolveNode:
    """Return the resolve node matching *package*, or an empty node."""
    package_id = package.get("id")
    return next(
        (node for node in _resolve_nodes(metadata) if node.get("id") == package_id),
        {},
    )


def _gpui_identity_violations(gpui: Package) -> list[str]:
    """Return version and source violations for the GPUI package."""
    violations: list[str] = []
    version = str(gpui.get("version", ""))
    if not version.startswith("0.3."):
        violations.append(f"gpui must be 0.3.x, found {package_label(gpui)}")
    if str(gpui.get("source", "")) != CRATES_IO_SOURCE:
        violations.append(f"gpui must come from crates.io, found {package_label(gpui)}")
    return violations


def _gpui_feature_violations(metadata: Metadata, gpui: Package) -> list[str]:
    """Return violations for the resolved GPUI feature set."""
    node = _resolve_node(metadata, gpui)
    features = node.get("features", [])
    violations: list[str] = []
    if "test-support" not in features:
        violations.append(f"gpui must enable test-support, found features {features}")
    if "stacker" in features:
        violations.append(f"gpui must keep stacker disabled, found features {features}")
    return violations


def _gpui_violations(
    by_name: PackagesByName,
    metadata: Metadata,
    violations: list[str],
) -> Package | None:
    """
    Validate the single GPUI node and its resolved features.

    Parameters
    ----------
    by_name : dict of str to list of collections.abc.Mapping
        Metadata packages indexed by name.
    metadata : collections.abc.Mapping of str to object
        The parsed `cargo metadata` document.
    violations : list of str
        The accumulator that receives any violations found.

    Returns
    -------
    collections.abc.Mapping of str to object or None
        The GPUI package when exactly one is present, otherwise ``None``.
    """
    found = by_name.get("gpui", [])
    if len(found) != 1:
        labels = ", ".join(package_label(package) for package in found) or "none"
        violations.append(f"expected one `gpui` package, found: {labels}")
        return None
    gpui = found[0]
    violations.extend(_gpui_identity_violations(gpui))
    violations.extend(_gpui_feature_violations(metadata, gpui))
    return gpui


def _harness_version_violation(harness: Package | None) -> str | None:
    """Return a violation unless *harness* is the staged 0.7.0 release."""
    if harness is None:
        return None
    version = str(harness.get("version", ""))
    if version != "0.7.0":
        return f"staged harness must be 0.7.0, found {package_label(harness)}"
    return None


def _component_version_violations(component: Package) -> list[str]:
    """Return version violations for the component package."""
    component_version = str(component.get("version", ""))
    if component_version == COMPONENT_BASELINE_VERSION:
        return []
    return [
        (
            "gpui-component must resolve to the 1.0.0 baseline, "
            f"found {package_label(component)}"
        )
    ]


def _component_violations(component: Package | None) -> list[str]:
    """
    Return version and source violations for the component package.

    Parameters
    ----------
    component : collections.abc.Mapping of str to object or None
        The resolved component package, or ``None`` when it is missing.

    Returns
    -------
    list of str
        The violations, empty when the component satisfies the contract.
    """
    if component is None:
        return []
    errors = _component_version_violations(component)
    if str(component.get("source", "")) != CRATES_IO_SOURCE:
        errors.append(
            f"gpui-component must come from crates.io, found {package_label(component)}"
        )
    return errors


def _reachability_violations(
    metadata: Metadata,
    gpui: Package,
    packages: tuple[tuple[str, Package | None], ...],
) -> list[str]:
    """Return violations for required packages that miss the GPUI node."""
    errors: list[str] = []
    gpui_id = str(gpui.get("id"))
    for label, package in packages:
        if package is not None and not _reaches(
            metadata, str(package.get("id")), gpui_id
        ):
            errors.append(f"{label} does not reach the single gpui node {gpui_id}")
    return errors


def _packages_list(metadata: Metadata) -> list[Package] | None:
    """Return the packages array, or ``None`` when it is malformed."""
    packages = metadata.get("packages", [])
    if not isinstance(packages, list):
        return None
    return [package for package in packages if isinstance(package, dict)]


def component_graph_violations(metadata: Metadata) -> list[str]:
    """
    Return every contract violation for a parsed metadata document.

    Parameters
    ----------
    metadata : collections.abc.Mapping of str to object
        The parsed `cargo metadata` JSON. It is expected to carry a
        ``packages`` array of package records and a ``resolve`` object whose
        ``nodes`` array lists resolved edges and features.

    Returns
    -------
    list of str
        The contract violations; an empty list means the component graph
        passes.
    """
    packages = _packages_list(metadata)
    if packages is None:
        return ["metadata must contain a packages array"]
    by_name = _packages_by_name(packages)
    violations = _legacy_chain_violations(by_name)
    fixture = _single_required_package(
        by_name, "published-gpui-e2e-fixture", violations
    )
    harness = _single_required_package(by_name, "rstest-bdd-harness-gpui", violations)
    component = _single_required_package(by_name, "gpui-component", violations)
    harness_violation = _harness_version_violation(harness)
    if harness_violation is not None:
        violations.append(harness_violation)
    violations.extend(_component_violations(component))
    gpui = _gpui_violations(by_name, metadata, violations)
    if gpui is not None:
        violations.extend(
            _reachability_violations(
                metadata,
                gpui,
                (
                    ("fixture", fixture),
                    ("harness", harness),
                    ("component", component),
                ),
            )
        )
    return violations
