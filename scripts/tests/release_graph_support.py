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
    raw_features = options.get("features")
    raw_optional = options.get("optional")
    raw_deps = options.get("deps")
    features = (
        typ.cast("cabc.Mapping[str, cabc.Sequence[str]]", raw_features)
        if isinstance(raw_features, dict)
        else {}
    )
    optional = (
        typ.cast("cabc.Sequence[str]", raw_optional)
        if isinstance(raw_optional, (list, tuple, set, frozenset))
        else ()
    )
    table = {feature: list(items) for feature, items in features.items()}
    for dep in optional:
        if not any(f"dep:{dep}" in items for items in table.values()):
            table.setdefault(dep, []).append(f"dep:{dep}")
    dependencies = [{"name": dep, "optional": True} for dep in optional]
    if isinstance(raw_deps, list):
        dependencies = [dict(entry) for entry in raw_deps]
        for entry in dependencies:
            if not entry.get("optional"):
                continue
            key = str(entry.get("rename") or entry["name"])
            if not any(f"dep:{key}" in items for items in table.values()):
                table.setdefault(key, []).append(f"dep:{key}")
    return {
        "id": f"id:{name}@{version}",
        "name": name,
        "version": version,
        "rust_version": rust_version,
        "dependencies": dependencies,
        "features": table,
    }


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
