"""Validate retained archives against the release train and package bounds.

The release candidate is a complete set of ``.crate`` archives for every
package named by ``lading.toml``. Inspection checks the set's identities,
versions, declared Rust floors and publishability, then unpacks the archives
into a temporary directory for the published-workspace dependency gate so
stale internal lower bounds are rejected before qualification or upload.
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
    from release_archives import ArchiveRecord

#: The floor expected for the reusable library crates other than GPUI.
LIBRARY_FLOOR = "1.88"
#: The CLI floor expected for ``cargo-bdd``.
CLI_FLOOR = "1.89"
#: The GPUI adapter floor declared for GPUI 0.3.0.
GPUI_FLOOR = "1.100"
#: The crate whose declared floor is the CLI floor.
CLI_CRATE = "cargo-bdd"
#: The adapter whose declared floor is the GPUI floor.
GPUI_CRATE = "rstest-bdd-harness-gpui"
#: Crates whose declared floor differs from the library floor.
_FLOOR_BY_CRATE = {CLI_CRATE: CLI_FLOOR, GPUI_CRATE: GPUI_FLOOR}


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
    source_revision:
        Git commit recorded in the candidate directory's stamp, if present.
    """

    package_dir: Path
    release_version: str
    archives: tuple[ArchiveRecord, ...]
    source_revision: str | None = None

    @property
    def by_name(self) -> dict[str, ArchiveRecord]:
        """Archives keyed by package name."""
        return {archive.name: archive for archive in self.archives}


def lading_order(repository: Path) -> tuple[str, ...]:
    """Return the release train from ``lading.toml``.

    Parameters
    ----------
    repository:
        Repository root holding ``lading.toml``.

    Returns
    -------
    tuple[str, ...]
        Package names in publish order.

    Raises
    ------
    ReleaseGateError
        If ``lading.toml`` cannot be read or declares no valid order list.
    """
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
    """Return the floor *name* must declare for this release.

    Parameters
    ----------
    name:
        Package name from the release train.

    Returns
    -------
    str
        ``1.89`` for ``cargo-bdd``, ``1.100`` for the GPUI adapter, and
        ``1.88`` for every other library crate.
    """
    return _FLOOR_BY_CRATE.get(name, LIBRARY_FLOOR)


def _set_problems(order: tuple[str, ...], names: list[str]) -> list[str]:
    """Return duplicate, missing and unexpected archive problems."""
    problems: list[str] = []
    duplicates = sorted({name for name in names if names.count(name) > 1})
    if duplicates:
        problems.append(f"duplicate archives: {', '.join(duplicates)}")
    missing = sorted(set(order) - set(names))
    if missing:
        problems.append(f"missing archives: {', '.join(missing)}")
    extra = sorted(set(names) - set(order))
    if extra:
        problems.append(f"unexpected archives: {', '.join(extra)}")
    return problems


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
    problems = _set_problems(order, names)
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
        floor, still carry a local path override, or fail the published
        workspace dependency gate.
    """
    from release_archives import inspect_archive

    order = lading_order(repository)
    release_version = _workspace_version(repository)
    _require_package_dir(package_dir)
    records = [inspect_archive(path) for path in sorted(package_dir.glob("*.crate"))]
    problems = _train_problems(order, release_version, records)
    if problems:
        raise ReleaseGateError("release candidate rejected:\n" + "\n".join(problems))
    problems.extend(_staged_manifest_problems(repository, records))
    if problems:
        raise ReleaseGateError("release candidate rejected:\n" + "\n".join(problems))
    by_name = {record.name: record for record in records}
    return CandidateSet(
        package_dir=package_dir,
        release_version=release_version,
        archives=tuple(by_name[name] for name in order),
        source_revision=_recorded_revision(package_dir),
    )


def _require_package_dir(package_dir: Path) -> None:
    """Raise when *package_dir* is not a directory."""
    if not package_dir.is_dir():
        message = f"candidate package directory {package_dir} does not exist"
        raise ReleaseGateError(message)


def _staged_manifest_problems(
    repository: Path, records: list[ArchiveRecord]
) -> list[str]:
    """Return problems from the published-workspace dependency gate."""
    from release_archives import extract_archive

    problems: list[str] = []
    with tempfile.TemporaryDirectory(prefix="release-inventory-") as temporary:
        staged = Path(temporary)
        for record in records:
            extract_archive(record.path, record.path.stem, staged)
        try:
            validate_staged_package_manifests(repository, staged)
        except ReleaseContractError as error:
            problems.append(f"internal dependency bounds rejected: {error}")
    return problems


def _recorded_revision(package_dir: Path) -> str | None:
    """Return the source revision recorded in *package_dir*, if any."""
    stamp = package_dir / ".source-revision"
    recorded = stamp.read_text(encoding="utf-8").strip() if stamp.is_file() else ""
    return recorded or None
