"""Normalize archive dependency tables and validate the release train.

The dependency-table normalization shared with archive inspection lives here
so that archive reading and release-train validation remain separate modules
within the release gate.
"""

import dataclasses as dc
import tempfile
import tomllib
import typing as typ
from pathlib import Path

from check_published_workspace_dependencies import (
    ReleaseContractError,
    validate_staged_package_manifests,
)
from release_command import ReleaseGateError

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from release_archives import ArchiveRecord

#: The library and adapter floor expected for the seven reusable crates.
LIBRARY_FLOOR = "1.88"
#: The CLI floor expected for ``cargo-bdd``.
CLI_FLOOR = "1.89"
#: The crate whose declared floor is the higher, CLI-only floor.
CLI_CRATE = "cargo-bdd"


@dc.dataclass(frozen=True, slots=True)
class CandidateSet:
    """The inspected release candidate in ``lading.toml`` order.

    Attributes
    ----------
    package_dir:
        Directory holding the retained archives.
    release_version:
        Version shared by every archive.
    archives:
        Archive records in release order.
    """

    package_dir: Path
    release_version: str
    archives: tuple[ArchiveRecord, ...]

    @property
    def by_name(self) -> dict[str, ArchiveRecord]:
        """Archives keyed by package name."""
        return {archive.name: archive for archive in self.archives}


#: Manifest dependency table names and their Cargo publish ``kind``.
_DEP_TABLES = (
    ("dependencies", "normal"),
    ("build-dependencies", "build"),
    ("dev-dependencies", "dev"),
)


def _normalized_table(
    table: object, table_name: str, kind: str, target: str | None
) -> cabc.Iterable[tuple[str, dict[str, object]]]:
    """Yield normalized entries of one dependency table."""
    if not isinstance(table, dict):
        return
    for key, spec in table.items():
        yield table_name, _normalize_dep(str(key), spec, kind, target)


def _dependency_tables(
    manifest: cabc.Mapping[str, object],
) -> cabc.Iterator[tuple[str, dict[str, object]]]:
    """Iterate dependency entries across normal, build and target tables.

    Each returned mapping carries ``name``, ``key``, ``kind`` and ``target``
    so the publish envelope can be derived from the normalized manifest
    without re-parsing the key string.

    Yields
    ------
    tuple[str, dict[str, object]]
        The table key and normalized dependency mapping.
    """
    for table_name, kind in _DEP_TABLES:
        yield from _normalized_table(manifest.get(table_name), table_name, kind, None)
    targets = manifest.get("target")
    if not isinstance(targets, dict):
        return
    for target_cfg, target_tables in targets.items():
        if not isinstance(target_tables, dict):
            continue
        for table_name, kind in _DEP_TABLES:
            yield from _normalized_table(
                target_tables.get(table_name),
                f"target.{target_cfg}.{table_name}",
                kind,
                str(target_cfg),
            )


def _normalize_dep(
    key: str, spec: object, kind: str, target: str | None
) -> dict[str, object]:
    """Normalize one dependency declaration into a mapping."""
    match spec:
        case str():
            normalized: dict[str, object] = {"version": spec}
        case dict():
            normalized = dict(spec)
        case _:
            normalized = {}
    normalized["key"] = key
    normalized["name"] = normalized.get("name", key)
    normalized["kind"] = kind
    normalized["target"] = normalized.get("target", target)
    return normalized


def _path_overrides(manifest: cabc.Mapping[str, object]) -> tuple[str, ...]:
    """Return sibling names whose non-dev normalized dependency still has a path."""
    return tuple(
        sorted({
            str(spec["name"])
            for _, spec in _dependency_tables(manifest)
            if spec.get("path") is not None and spec.get("kind") != "dev"
        })
    )


def lading_order(repository: Path) -> tuple[str, ...]:
    """Return the release train from ``lading.toml``."""
    try:
        manifest = tomllib.loads((repository / "lading.toml").read_text("utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        message = f"cannot read lading.toml: {error}"
        raise ReleaseGateError(message) from error
    order = manifest.get("publish", {}).get("order")
    if not isinstance(order, list) or not all(isinstance(n, str) for n in order):
        message = "lading.toml publish.order must be a list of package names"
        raise ReleaseGateError(message)
    return tuple(order)


def _workspace_version(repository: Path) -> str:
    """Return the workspace's declared release version."""
    manifest = tomllib.loads((repository / "Cargo.toml").read_text("utf-8"))
    version = manifest.get("workspace", {}).get("package", {}).get("version")
    if not isinstance(version, str):
        message = "workspace manifest has no [workspace.package] version"
        raise ReleaseGateError(message)
    return version


def expected_floor(name: str) -> str:
    """Return the floor *name* must declare for this release."""
    return CLI_FLOOR if name == CLI_CRATE else LIBRARY_FLOOR


def _train_problems(
    order: tuple[str, ...],
    release_version: str,
    records: list[ArchiveRecord],
) -> list[str]:
    """Return every problem with the archive set against the train.

    Parameters
    ----------
    order:
        Release order from ``lading.toml``.
    release_version:
        Workspace release version.
    records:
        Inspected archives.

    Returns
    -------
    list[str]
        Problems found; empty when the train is valid.
    """
    names = [record.name for record in records]
    problems: list[str] = []
    duplicates = sorted({n for n in names if names.count(n) > 1})
    if duplicates:
        problems.append(f"duplicate archives: {', '.join(duplicates)}")
    missing = sorted(set(order) - set(names))
    if missing:
        problems.append(f"missing archives: {', '.join(missing)}")
    extra = sorted(set(names) - set(order))
    if extra:
        problems.append(f"unexpected archives: {', '.join(extra)}")
    by_name = {record.name: record for record in records}
    for name in order:
        record = by_name.get(name)
        if record is not None:
            problems.extend(_archive_problems(record, release_version))
    return problems


def _archive_problems(record: ArchiveRecord, release_version: str) -> list[str]:
    """Return version, floor, override and publish problems for one archive."""
    problems: list[str] = []
    name = record.name
    if record.version != release_version:
        problems.append(
            f"{name}: archive version {record.version} differs from "
            f"workspace release {release_version}"
        )
    expected = expected_floor(name)
    if record.rust_version != expected:
        problems.append(
            f"{name}: declares rust-version {record.rust_version!r}, "
            f"expected {expected!r}"
        )
    if record.path_overrides:
        problems.append(
            f"{name}: normalized manifest still has path overrides for "
            f"{', '.join(record.path_overrides)}"
        )
    if record.publish in ([], False):
        problems.append(f"{name}: archive sets publish = false")
    return problems


def inspect_package_dir(repository: Path, package_dir: Path) -> CandidateSet:
    """Inspect every archive in *package_dir* and validate the train.

    Parameters
    ----------
    repository:
        Repository root holding ``lading.toml`` and the workspace manifest.
    package_dir:
        Directory of retained ``.crate`` files.

    Returns
    -------
    CandidateSet
        The archives in release order.

    Raises
    ------
    ReleaseGateError
        If archives are missing, extra, duplicated, mismatched in version or
        floor, or still carry a local path override.
    """
    from release_archives import extract_archive, inspect_archive

    order = lading_order(repository)
    release_version = _workspace_version(repository)
    if not package_dir.is_dir():
        message = f"candidate package directory {package_dir} does not exist"
        raise ReleaseGateError(message)
    records = [inspect_archive(path) for path in sorted(package_dir.glob("*.crate"))]
    problems = _train_problems(order, release_version, records)
    if problems:
        raise ReleaseGateError("release candidate rejected:\n" + "\n".join(problems))
    with tempfile.TemporaryDirectory(prefix="release-inventory-") as temporary:
        staged = Path(temporary)
        for record in records:
            root = record.path.name.removesuffix(".crate")
            extract_archive(record.path, root, staged)
        try:
            validate_staged_package_manifests(repository, staged)
        except ReleaseContractError as error:
            problems.append(f"internal dependency bounds rejected: {error}")
    if problems:
        raise ReleaseGateError("release candidate rejected:\n" + "\n".join(problems))
    by_name = {record.name: record for record in records}
    return CandidateSet(
        package_dir=package_dir,
        release_version=release_version,
        archives=tuple(by_name[name] for name in order),
    )
