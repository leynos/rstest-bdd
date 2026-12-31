"""Inspect retained ``.crate`` archives and the release train they form.

A release candidate is the set of ``.crate`` files ``cargo package`` wrote
for the eight publishable crates. This module reads each archive's normalized
``Cargo.toml`` without unpacking it onto the checkout, records the package,
version, effective ``rust-version``, SHA-256 and source override state, and
checks the set against the release train declared in ``lading.toml``. Archive
inspection is a separate step from preparation and upload: the same bytes are
later unpacked into an isolated consumer, and the digest recorded here is the
digest admission binds to.
"""

import dataclasses as dc
import hashlib
import tarfile
import tomllib
import typing as typ
from pathlib import Path, PurePosixPath

from release_command import ReleaseGateError
from release_inventory import _dependency_tables, _path_overrides

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: One dependency table entry: its key and specification mapping.
type DependencySpec = dict[str, object]


@dc.dataclass(frozen=True, slots=True)
class ArchiveRecord:
    """What one retained archive declares.

    Attributes
    ----------
    name:
        Package name from the normalized manifest.
    version:
        Package version.
    rust_version:
        Effective declared ``rust-version``, or ``None`` when absent.
    sha256:
        SHA-256 of the archive bytes.
    path:
        Location of the retained ``.crate`` file.
    path_overrides:
        Sibling dependencies whose manifest still names a local ``path``.
    publish:
        Normalized ``publish`` value; ``None`` when unset.
    dependencies:
        Normalized dependency entries keyed by dependency name.
    """

    name: str
    version: str
    rust_version: str | None
    sha256: str
    path: Path
    path_overrides: tuple[str, ...]
    publish: object
    dependencies: cabc.Mapping[str, DependencySpec]

    def to_json(self) -> dict[str, object]:
        """Return a JSON-compatible record for the candidate manifest."""
        return {
            "name": self.name,
            "version": self.version,
            "rust_version": self.rust_version,
            "sha256": self.sha256,
            "path_overrides": list(self.path_overrides),
            "publish": self.publish,
        }


def archive_digest(path: Path) -> str:
    """Return the hexadecimal SHA-256 of *path*.

    Parameters
    ----------
    path:
        Archive or file to hash.

    Returns
    -------
    str
        The 64-character hexadecimal digest.
    """
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def _member_path(member: tarfile.TarInfo, root: str) -> bool:
    """Return whether *member* is a plain file inside the ``root/`` tree."""
    parts = PurePosixPath(member.name).parts
    return member.isfile() and parts[:1] == (root,) and ".." not in parts


def read_archive_manifest(archive: Path) -> dict[str, object]:
    """Read the normalized ``Cargo.toml`` from one ``.crate`` archive.

    Parameters
    ----------
    archive:
        The ``.crate`` file.

    Returns
    -------
    dict[str, object]
        Parsed TOML document.

    Raises
    ------
    ReleaseGateError
        If the archive is not one ``name-version/`` tree or has no manifest.
    """
    root = archive.name.removesuffix(".crate")
    manifest_name = f"{root}/Cargo.toml"
    try:
        with tarfile.open(archive, "r:gz") as tar:
            for member in tar.getmembers():
                if not _member_path(member, root):
                    message = (
                        f"{archive.name}: member {member.name!r} is outside {root}/"
                    )
                    raise ReleaseGateError(message)
                if member.name == manifest_name:
                    extracted = tar.extractfile(member)
                    if extracted is None:
                        break
                    return tomllib.loads(extracted.read().decode("utf-8"))
    except (OSError, tarfile.TarError, tomllib.TOMLDecodeError) as error:
        message = f"{archive.name} cannot be read as a crate archive: {error}"
        raise ReleaseGateError(message) from error
    message = f"{archive.name} has no {manifest_name}"
    raise ReleaseGateError(message)


def inspect_archive(archive: Path) -> ArchiveRecord:
    """Inspect one archive and return its record.

    Parameters
    ----------
    archive:
        The retained ``.crate`` file.

    Returns
    -------
    ArchiveRecord
        Package identity, floor, digest and dependency declarations.

    Raises
    ------
    ReleaseGateError
        If the normalized manifest lacks a package table.
    """
    manifest = read_archive_manifest(archive)
    package = manifest.get("package")
    if not isinstance(package, dict):
        message = f"{archive.name} has no [package] table"
        raise ReleaseGateError(message)
    name = package.get("name")
    version = package.get("version")
    rust_version = package.get("rust-version")
    dependencies = {
        key: spec
        for key, spec in _dependency_tables(manifest)
        if spec.get("kind") != "dev"
    }
    return ArchiveRecord(
        name=str(name),
        version=str(version),
        rust_version=str(rust_version) if rust_version is not None else None,
        sha256=archive_digest(archive),
        path=archive,
        path_overrides=_path_overrides(manifest),
        publish=package.get("publish"),
        dependencies=dependencies,
    )


def extract_archive(archive: Path, root: str, destination: Path) -> None:
    """Extract *archive* when every member stays inside its ``root/`` tree.

    Parameters
    ----------
    archive:
        The ``.crate`` file to unpack.
    root:
        Expected top-level directory name inside the archive.
    destination:
        Directory to unpack into.

    Raises
    ------
    ReleaseGateError
        If a member lies outside the archive root or the archive cannot be
        read.
    """
    try:
        with tarfile.open(archive, "r:gz") as tar:
            for member in tar.getmembers():
                parts = PurePosixPath(member.name).parts
                if parts[:1] != (root,) or ".." in parts:
                    message = (
                        f"{archive.name}: member {member.name!r} is outside {root}/"
                    )
                    raise ReleaseGateError(message)
            tar.extractall(destination, filter="data")
    except (OSError, tarfile.TarError) as error:
        message = f"{archive.name} cannot be unpacked: {error}"
        raise ReleaseGateError(message) from error
