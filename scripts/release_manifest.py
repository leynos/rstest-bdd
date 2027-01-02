"""Read dependency and feature tables from a normalized crate manifest.

Cargo's packaged ``Cargo.toml`` is the projection a registry receives. Archive
inspection, release-train validation and publish envelope construction all
read the same dependency and feature tables from it. Keeping that projection
in one module lets those modules import it directly instead of importing each
other cyclically or reaching into private helpers.
"""

import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: One normalized dependency entry, carrying its key, package name and kind.
type DependencySpec = dict[str, object]

#: Manifest dependency table names and their Cargo publish ``kind``.
DEP_TABLES = (
    ("dependencies", "normal"),
    ("build-dependencies", "build"),
    ("dev-dependencies", "dev"),
)


def _normalize_dependency(
    key: str, spec: object, kind: str, target: str | None
) -> DependencySpec:
    """Return one dependency declaration as a normalized mapping."""
    match spec:
        case str():
            normalized: DependencySpec = {"version": spec}
        case dict():
            normalized = dict(spec)
        case _:
            normalized = {}
    normalized["key"] = key
    package = normalized.get("package")
    declared_name = normalized.get("name")
    if isinstance(package, str):
        normalized["name"] = package
    elif isinstance(declared_name, str):
        normalized["name"] = declared_name
    else:
        normalized["name"] = key
    normalized["kind"] = kind
    normalized["target"] = normalized.get("target", target)
    return normalized


def _table_entries(
    table: object, table_name: str, kind: str, target: str | None
) -> cabc.Iterator[tuple[str, DependencySpec]]:
    """Yield ``(identity, spec)`` for one dependency table."""
    if not isinstance(table, dict):
        return
    for key, spec in table.items():
        identity = f"{table_name}.{key}"
        yield identity, _normalize_dependency(str(key), spec, kind, target)


def dependency_entries(
    manifest: cabc.Mapping[str, object],
) -> cabc.Iterator[tuple[str, DependencySpec]]:
    """Iterate normalized dependency entries of *manifest*.

    Each entry is keyed by a unique identity that combines the table path
    (including any target cfg) and the dependency key, so two dependencies in
    one table never overwrite each other in a mapping.

    Parameters
    ----------
    manifest:
        Parsed normalized ``Cargo.toml`` document.

    Yields
    ------
    tuple[str, DependencySpec]
        The unique entry identity and its normalized dependency mapping.
    """
    for table_name, kind in DEP_TABLES:
        yield from _table_entries(manifest.get(table_name), table_name, kind, None)
    targets = manifest.get("target")
    if not isinstance(targets, dict):
        return
    for target_cfg, target_tables in targets.items():
        if not isinstance(target_tables, dict):
            continue
        for table_name, kind in DEP_TABLES:
            yield from _table_entries(
                target_tables.get(table_name),
                f"target.{target_cfg}.{table_name}",
                kind,
                str(target_cfg),
            )


def path_overrides(manifest: cabc.Mapping[str, object]) -> tuple[str, ...]:
    """Return sibling packages whose non-dev dependency still has a path.

    Parameters
    ----------
    manifest:
        Parsed normalized ``Cargo.toml`` document.

    Returns
    -------
    tuple[str, ...]
        Sorted package names with a non-dev ``path`` dependency.
    """
    return tuple(
        sorted({
            str(spec["name"])
            for _, spec in dependency_entries(manifest)
            if spec.get("path") is not None and spec.get("kind") != "dev"
        })
    )


def package_features(
    manifest: cabc.Mapping[str, object],
) -> dict[str, list[str]]:
    """Return the package's feature table as plain lists.

    Parameters
    ----------
    manifest:
        Parsed normalized ``Cargo.toml`` document.

    Returns
    -------
    dict[str, list[str]]
        Feature name to its enabled feature or dependency items; empty when
        the manifest declares no features.
    """
    table = manifest.get("features")
    if not isinstance(table, dict):
        return {}
    return {
        str(name): [str(item) for item in values]
        for name, values in table.items()
        if isinstance(values, list)
    }
