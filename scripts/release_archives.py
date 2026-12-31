"""Inspect retained ``.crate`` archives and the release train they form.

A release candidate is the set of ``.crate`` files ``cargo package`` wrote
for the eight publishable crates. This module reads each archive's normalized
``Cargo.toml`` without unpacking it onto the checkout, records the package,
version, effective ``rust-version``, SHA-256, source override state, feature
table and the publication metadata the registry envelope carries, and checks
the set against the release train declared in ``lading.toml``. Archive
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
from release_manifest import (
    DependencySpec,
    dependency_entries,
    package_features,
    path_overrides,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: Package fields forwarded into the crates.io publish envelope. Cargo 1.88
#: manifests spell ``license_file`` as ``license-file``; a normalized manifest
#: may use either, so both lookups feed the single ``license_file`` metadata
#: key.
_PUBLISH_FIELDS = (
    "description",
    "documentation",
    "homepage",
    "repository",
    "license",
    "links",
)
#: Manifest spellings of the license-file field, checked in order.
_LICENSE_FILE_KEYS = ("license-file", "license_file")
#: List-valued package fields forwarded into the publish envelope.
_LIST_FIELDS = ("authors", "keywords", "categories")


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
        Normalized dependency entries keyed by their manifest identity.
    features:
        Feature definitions from the normalized manifest.
    metadata:
        Publication metadata read from the normalized manifest.
    readme:
        README text inside the archive, or ``None`` when the manifest names
        none.
    readme_file:
        Relative README path declared by the manifest, or ``None``.
    """

    name: str
    version: str
    rust_version: str | None
    sha256: str
    path: Path
    path_overrides: tuple[str, ...]
    publish: object
    dependencies: cabc.Mapping[str, DependencySpec]
    features: cabc.Mapping[str, list[str]] = dc.field(default_factory=dict)
    metadata: cabc.Mapping[str, object] = dc.field(default_factory=dict)
    readme: str | None = None
    readme_file: str | None = None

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


def _archive_members(archive: Path, root: str) -> dict[str, bytes]:
    """Read every plain file of the ``root/`` tree into memory."""
    members: dict[str, bytes] = {}
    with tarfile.open(archive, "r:gz") as tar:
        for member in tar.getmembers():
            if not _member_path(member, root):
                message = f"{archive.name}: member {member.name!r} is outside {root}/"
                raise ReleaseGateError(message)
            extracted = tar.extractfile(member)
            if extracted is not None:
                relative = PurePosixPath(member.name).relative_to(root)
                members[str(relative)] = extracted.read()
    return members


def _read_archive_manifest(
    archive: Path,
) -> tuple[dict[str, object], dict[str, bytes]]:
    """Read the normalized manifest and files of one archive."""
    root = archive.stem
    try:
        members = _archive_members(archive, root)
    except (OSError, tarfile.TarError) as error:
        message = f"{archive.name} cannot be read as a crate archive: {error}"
        raise ReleaseGateError(message) from error
    manifest_bytes = members.get("Cargo.toml")
    if manifest_bytes is None:
        message = f"{archive.name} has no {root}/Cargo.toml"
        raise ReleaseGateError(message)
    try:
        return tomllib.loads(manifest_bytes.decode("utf-8")), members
    except tomllib.TOMLDecodeError as error:
        message = f"{archive.name} has an unparsable Cargo.toml: {error}"
        raise ReleaseGateError(message) from error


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
    """
    return _read_archive_manifest(archive)[0]


def _metadata_fields(package: cabc.Mapping[str, object]) -> dict[str, object]:
    """Return publication metadata fields from a normalized package table."""
    metadata: dict[str, object] = {}
    for name in _PUBLISH_FIELDS:
        value = package.get(name)
        metadata[name] = str(value) if isinstance(value, str) else None
    license_file = next(
        (
            package[key]
            for key in _LICENSE_FILE_KEYS
            if isinstance(package.get(key), str)
        ),
        None,
    )
    metadata["license_file"] = str(license_file) if license_file is not None else None
    for name in _LIST_FIELDS:
        value = package.get(name)
        metadata[name] = (
            [str(item) for item in value] if isinstance(value, list) else []
        )
    return metadata


def inspect_archive(archive: Path) -> ArchiveRecord:
    """Inspect one archive and return its record.

    Parameters
    ----------
    archive:
        The retained ``.crate`` file.

    Returns
    -------
    ArchiveRecord
        Package identity, floor, digest, dependency declarations, features and
        publication metadata.

    Raises
    ------
    ReleaseGateError
        If the normalized manifest lacks a package table.
    """
    manifest, members = _read_archive_manifest(archive)
    package = manifest.get("package")
    if not isinstance(package, dict):
        message = f"{archive.name} has no [package] table"
        raise ReleaseGateError(message)
    dependencies = {
        identity: spec
        for identity, spec in dependency_entries(manifest)
        if spec.get("kind") != "dev"
    }
    declared_readme = package.get("readme")
    readme_file = declared_readme if isinstance(declared_readme, str) else None
    readme = (
        members[readme_file].decode("utf-8", "replace")
        if readme_file is not None and readme_file in members
        else None
    )
    rust_version = package.get("rust-version")
    return ArchiveRecord(
        name=str(package.get("name")),
        version=str(package.get("version")),
        rust_version=str(rust_version) if rust_version is not None else None,
        sha256=archive_digest(archive),
        path=archive,
        path_overrides=path_overrides(manifest),
        publish=package.get("publish"),
        dependencies=dependencies,
        features=package_features(manifest),
        metadata=_metadata_fields(package),
        readme=readme,
        readme_file=typ.cast("str | None", readme_file),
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
