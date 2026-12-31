#!/usr/bin/env python3
"""Inspect the published GPUI component consumer graph.

The published end-to-end fixture resolves the staged 0.7.0 harness beside
`gpui-component` 1.0.0 under its optional `component-compat` feature. This
module owns the pure graph query over `cargo metadata` output: it requires a
single crates.io GPUI 0.3.x node with `test-support` and no `stacker` feature,
reached by the fixture, the harness, and the component, and rejects the legacy
`stacksafe` and `proc-macro-error2` chain. It performs no I/O; the callers run
the locked offline metadata command and pass the parsed JSON here.
"""

import re
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc


def package_label(package: cabc.Mapping[str, typ.Any]) -> str:
    """Render one metadata package as name, version, and source."""
    return f"{package.get('name')} {package.get('version')} {package.get('source')}"


def _reaches(
    metadata: cabc.Mapping[str, typ.Any], package_id: str, target_id: str
) -> bool:
    """Return whether *package_id* reaches *target_id* in the resolve graph."""
    resolve = metadata.get("resolve")
    if not isinstance(resolve, dict):
        return False
    nodes = resolve.get("nodes")
    if not isinstance(nodes, list):
        return False
    by_id = {
        node["id"]: node for node in nodes if isinstance(node, dict) and "id" in node
    }
    seen: set[str] = set()
    pending = [package_id]
    while pending:
        current = pending.pop()
        if current == target_id:
            return True
        if current in seen:
            continue
        seen.add(current)
        node = by_id.get(current, {})
        deps = node.get("deps", []) if isinstance(node, dict) else []
        pending.extend(
            dependency["pkg"]
            for dependency in deps
            if isinstance(dependency, dict) and "pkg" in dependency
        )
    return False


def _packages_by_name(
    packages: cabc.Iterable[cabc.Mapping[str, typ.Any]],
) -> dict[str, list[cabc.Mapping[str, typ.Any]]]:
    """Index metadata packages by their name."""
    by_name: dict[str, list[cabc.Mapping[str, typ.Any]]] = {}
    for package in packages:
        by_name.setdefault(str(package.get("name")), []).append(package)
    return by_name


def _legacy_chain_violations(
    by_name: cabc.Mapping[str, list[cabc.Mapping[str, typ.Any]]],
) -> list[str]:
    """Report any forbidden legacy stack macros present in the graph."""
    violations: list[str] = []
    for forbidden in (
        "stacker",
        "stacksafe",
        "stacksafe-macro",
        "proc-macro-error2",
        "proc-macro-error-attr2",
    ):
        found = by_name.get(forbidden, [])
        if found:
            labels = ", ".join(package_label(package) for package in found)
            violations.append(f"forbidden dependency `{forbidden}` present: {labels}")
    return violations


def _single_required_package(
    by_name: cabc.Mapping[str, list[cabc.Mapping[str, typ.Any]]],
    name: str,
    violations: list[str],
) -> cabc.Mapping[str, typ.Any] | None:
    """Return the sole package named *name*, or record a violation."""
    found = by_name.get(name, [])
    if len(found) != 1:
        labels = ", ".join(package_label(package) for package in found) or "none"
        violations.append(f"expected one `{name}` package, found: {labels}")
        return None
    return found[0]


def _gpui_violations(
    by_name: cabc.Mapping[str, list[cabc.Mapping[str, typ.Any]]],
    metadata: cabc.Mapping[str, typ.Any],
    violations: list[str],
) -> cabc.Mapping[str, typ.Any] | None:
    """Validate the single GPUI node and its resolved features."""
    found = by_name.get("gpui", [])
    if len(found) != 1:
        labels = ", ".join(package_label(package) for package in found) or "none"
        violations.append(f"expected one `gpui` package, found: {labels}")
        return None
    gpui = found[0]
    version = str(gpui.get("version", ""))
    source = str(gpui.get("source", ""))
    if not version.startswith("0.3."):
        violations.append(f"gpui must be 0.3.x, found {package_label(gpui)}")
    if source != "registry+https://github.com/rust-lang/crates.io-index":
        violations.append(f"gpui must come from crates.io, found {package_label(gpui)}")
    resolve = metadata.get("resolve")
    nodes = resolve.get("nodes", []) if isinstance(resolve, dict) else []
    node = next(
        (
            candidate
            for candidate in nodes
            if isinstance(candidate, dict) and candidate.get("id") == gpui.get("id")
        ),
        None,
    )
    features = node.get("features", []) if isinstance(node, dict) else []
    if "test-support" not in features:
        violations.append(f"gpui must enable test-support, found features {features}")
    if "stacker" in features:
        violations.append(f"gpui must keep stacker disabled, found features {features}")
    return gpui


def _harness_version_violation(
    harness: cabc.Mapping[str, typ.Any] | None,
) -> str | None:
    """Return a violation unless *harness* is the staged 0.7.0 release."""
    if harness is None:
        return None
    version = str(harness.get("version", ""))
    if version != "0.7.0":
        return f"staged harness must be 0.7.0, found {package_label(harness)}"
    return None


def _component_violations(component: cabc.Mapping[str, typ.Any] | None) -> list[str]:
    """Return version and source violations for the component package."""
    if component is None:
        return []
    component_version = str(component.get("version", ""))
    errors: list[str] = []
    if not re.fullmatch(r"1\.\d+\.\d+", component_version) or (
        tuple(map(int, component_version.split("."))) < (1, 0, 0)
    ):
        errors.append(
            f"gpui-component must be >= 1.0.0, found {package_label(component)}"
        )
    if not str(component.get("source", "")).startswith("registry+"):
        errors.append(
            f"gpui-component must come from crates.io, found {package_label(component)}"
        )
    return errors


def _reachability_violations(
    metadata: cabc.Mapping[str, typ.Any],
    gpui: cabc.Mapping[str, typ.Any],
    packages: tuple[tuple[str, cabc.Mapping[str, typ.Any] | None], ...],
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


def component_graph_violations(
    metadata: cabc.Mapping[str, typ.Any],
) -> list[str]:
    """Return every contract violation for a parsed metadata document."""
    packages = metadata.get("packages", [])
    if not isinstance(packages, list):
        return ["metadata must contain a packages array"]
    by_name = _packages_by_name(p for p in packages if isinstance(p, dict))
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
