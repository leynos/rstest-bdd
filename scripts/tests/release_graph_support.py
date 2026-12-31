"""Builders for synthetic ``cargo metadata`` documents in graph tests.

The release graph tests describe small resolved graphs by hand. These
builders keep each test focused on the relationship under examination —
optional edges, build edges, weak feature items — rather than on the shape of
``cargo metadata`` JSON.
"""

import json
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc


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

    ``spec`` may carry ``optional`` dependency names and ``features`` in
    Cargo metadata's package feature table shape. Optional dependencies
    without an explicit ``dep:name`` entry get Cargo's implicit feature of the
    same name.

    Returns
    -------
    dict[str, object]
        The package record.
    """
    options = spec or {}
    raw_features = options.get("features")
    raw_optional = options.get("optional")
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
    return {
        "id": f"id:{name}@{version}",
        "name": name,
        "version": version,
        "rust_version": rust_version,
        "dependencies": [{"name": dep, "optional": True} for dep in optional],
        "features": table,
    }


def _node(
    name: str,
    version: str,
    deps: cabc.Sequence[tuple[str, cabc.Sequence[tuple[str | None, str | None]]]],
    spec: dict[str, object] | None = None,
) -> dict[str, object]:
    """Build one resolve node from ``(target package name, kinds)`` pairs."""
    options = spec or {}
    versions = options.get("versions")
    known: dict[str, str] = dict(versions) if isinstance(versions, dict) else {}
    features = options.get("features")
    feature_list = list(features) if isinstance(features, (list, tuple)) else []
    return {
        "id": f"id:{name}@{version}",
        "features": feature_list,
        "deps": [
            {
                "name": target,
                "pkg": f"id:{target}@{known.get(target, '0.7.0')}",
                "dep_kinds": [{"kind": kind, "target": cfg} for kind, cfg in kinds],
            }
            for target, kinds in deps
        ],
    }
