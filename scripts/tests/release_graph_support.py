"""Builders for synthetic ``cargo metadata`` documents in graph tests.

The release graph tests describe small resolved graphs by hand. These
builders keep each test focused on the relationship under examination —
optional edges, build edges, weak feature items — rather than on the shape of
``cargo metadata`` JSON.
"""

import collections.abc as cabc  # ruff: ignore[typing-only-standard-library-import] - runtime annotation use
import json
import typing as typ


def _meta(packages: list[dict[str, object]], nodes: list[dict[str, object]]) -> str:
    """Render a ``cargo metadata`` document with a resolve section."""
    return json.dumps({
        "packages": packages,
        "resolve": {"root": packages[0]["id"] if packages else None, "nodes": nodes},
    })


def _pkg(
    name: str,
    version: str,
    rust_version: str | None = None,
    spec: dict[str, object] | None = None,
) -> dict[str, object]:
    """Build one package record.

    ``spec`` may carry ``optional`` dependency names, ``deps`` entries in
    ``cargo metadata``'s dependency shape (for renamed or repeated keys), and
    ``features`` in Cargo metadata's package feature table shape. Optional
    dependencies without an explicit ``dep:name`` entry get Cargo's implicit
    feature of the same name.

    Returns
    -------
    dict[str, object]
        The package record.
    """
    options = spec or {}
    table = _feature_table(options.get("features"))
    dependencies = _dependencies(options, table)
    return {
        "id": f"id:{name}@{version}",
        "name": name,
        "version": version,
        "rust_version": rust_version,
        "source": options.get("source"),
        "dependencies": dependencies,
        "features": table,
    }


def _dependencies(
    options: cabc.Mapping[str, object], table: dict[str, list[str]]
) -> list[dict[str, object]]:
    """Return the dependency list for *options* and add implicit features."""
    raw_deps = options.get("deps")
    if isinstance(raw_deps, list):
        dependencies = [dict(entry) for entry in raw_deps]
        for entry in dependencies:
            if entry.get("optional"):
                _ensure_implicit_dep(table, str(entry.get("rename") or entry["name"]))
        return dependencies
    optional = _optional_names(options.get("optional"))
    for dep in optional:
        _ensure_implicit_dep(table, dep)
    return [{"name": dep, "optional": True} for dep in optional]


def _feature_table(raw: object) -> dict[str, list[str]]:
    """Return the feature table from a ``features`` spec value."""
    if not isinstance(raw, dict):
        return {}
    features = typ.cast("cabc.Mapping[str, cabc.Sequence[str]]", raw)
    return {feature: list(items) for feature, items in features.items()}


def _optional_names(raw: object) -> tuple[str, ...]:
    """Return optional dependency names from an ``optional`` spec value."""
    if not isinstance(raw, (list, tuple, set, frozenset)):
        return ()
    return tuple(typ.cast("cabc.Sequence[str]", raw))


def _ensure_implicit_dep(table: dict[str, list[str]], key: str) -> None:
    """Add Cargo's implicit ``dep:key`` feature when no explicit one exists."""
    if not any(f"dep:{key}" in items for items in table.values()):
        table.setdefault(key, []).append(f"dep:{key}")


def _node(
    name: str,
    version: str,
    deps: cabc.Sequence[
        tuple[str, cabc.Sequence[tuple[str | None, str | None]]]
        | tuple[str, str, cabc.Sequence[tuple[str | None, str | None]]]
    ],
    spec: dict[str, object] | None = None,
) -> dict[str, object]:
    """Build one resolve node from ``(edge name, kinds)`` dependency tuples.

    A dependency tuple may name three items ``(edge name, target package,
    kinds)`` when Cargo's edge name differs from the target package name, as
    for a renamed or hyphenated alias.

    Returns
    -------
    dict[str, object]
        The resolve node record.
    """
    options = spec or {}
    versions = options.get("versions")
    known: dict[str, str] = dict(versions) if isinstance(versions, dict) else {}
    features = options.get("features")
    feature_list = list(features) if isinstance(features, (list, tuple)) else []
    edges: list[dict[str, object]] = []
    for entry in deps:
        if len(entry) == 3:  # ruff: ignore[magic-value-comparison] - tuple shape
            edge_name, target, kinds = entry
        else:
            edge_name, kinds = entry
            target = edge_name
        edges.append({
            "name": edge_name,
            "pkg": f"id:{target}@{known.get(edge_name, '0.7.0')}",
            "dep_kinds": [{"kind": kind, "target": cfg} for kind, cfg in kinds],
        })
    return {
        "id": f"id:{name}@{version}",
        "features": feature_list,
        "deps": edges,
    }
