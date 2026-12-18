#!/usr/bin/env python3
"""Workspace and package metadata used to reproduce Cargo test environments.

The warm-up recipes need package-level values Cargo exports to test processes
(``CARGO_PKG_*`` and ``CARGO_MANIFEST_*``) and the checked-in manifest details
that drive trybuild project generation. This module reads those values from the
workspace manifests with :mod:`tomllib`; it never executes Cargo or a test.
"""

import dataclasses
import os
import tomllib
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

from warm_fixture_errors import fail


@dataclasses.dataclass(frozen=True, slots=True)
class PackageFacts:
    """The manifest values Cargo exports to a package's test process."""

    name: str
    manifest_dir: Path
    manifest_path: Path
    version: str
    authors: tuple[str, ...]
    description: str
    homepage: str
    license: str
    license_file: str
    readme: str
    repository: str
    rust_version: str
    bin_names: tuple[str, ...]

    def package_environment(
        self,
        *,
        nextest: bool,
        bin_dir: Path,
    ) -> dict[str, str]:
        """Return Cargo's package variables for a test process.

        Parameters
        ----------
        nextest : bool
            Whether the process would be started by nextest, which omits
            ``CARGO_MANIFEST_PATH`` and ``CARGO_PKG_README`` and normalizes
            ``CARGO_PKG_RUST_VERSION`` to three components.
        bin_dir : Path
            Directory holding the package's built binaries.

        Returns
        -------
        dict[str, str]
            The ``CARGO_*`` variables describing this package.
        """
        major, minor, patch, pre = _version_parts(self.version)
        rust_version = (
            _normalize_rust_version(self.rust_version) if nextest else self.rust_version
        )
        values = {
            "CARGO_MANIFEST_DIR": str(self.manifest_dir),
            "CARGO_PKG_AUTHORS": ":".join(self.authors),
            "CARGO_PKG_DESCRIPTION": self.description,
            "CARGO_PKG_HOMEPAGE": self.homepage,
            "CARGO_PKG_LICENSE": self.license,
            "CARGO_PKG_LICENSE_FILE": self.license_file,
            "CARGO_PKG_NAME": self.name,
            "CARGO_PKG_REPOSITORY": self.repository,
            "CARGO_PKG_RUST_VERSION": rust_version,
            "CARGO_PKG_VERSION": self.version,
            "CARGO_PKG_VERSION_MAJOR": major,
            "CARGO_PKG_VERSION_MINOR": minor,
            "CARGO_PKG_VERSION_PATCH": patch,
            "CARGO_PKG_VERSION_PRE": pre,
        }
        if not nextest:
            values["CARGO_MANIFEST_PATH"] = str(self.manifest_path)
            values["CARGO_PKG_README"] = self.readme
        suffix = ".exe" if os.name == "nt" else ""
        for binary in self.bin_names:
            values[f"CARGO_BIN_EXE_{binary}"] = str(bin_dir / f"{binary}{suffix}")
        return values


def _version_parts(version: str) -> tuple[str, str, str, str]:
    """Split *version* into Cargo's four numeric/pre-release fields."""
    core, _, pre = version.partition("-")
    major, _, rest = core.partition(".")
    minor, _, patch = rest.partition(".")
    return major, minor, patch, pre


_SEMVER_COMPONENTS = 3


def _normalize_rust_version(version: str) -> str:
    """Normalize a manifest rust-version to nextest's three-part spelling."""
    if not version:
        return version
    core, separator, pre = version.partition("-")
    parts = core.split(".")
    while len(parts) < _SEMVER_COMPONENTS:
        parts.append("0")
    return ".".join(parts) + (f"-{pre}" if separator else "")


def _inherit(
    table: dict[str, object], key: str, workspace: dict[str, object]
) -> object:
    """Resolve one package field from its manifest or workspace inheritance."""
    value = table.get(key)
    if isinstance(value, dict) and value.get("workspace") is True:
        return workspace.get(key)
    return value


def _string_field(
    table: dict[str, object], key: str, workspace: dict[str, object]
) -> str:
    """Return an inherited or explicit string package field."""
    value = _inherit(table, key, workspace)
    return value if isinstance(value, str) else ""


def _list_field(
    table: dict[str, object], key: str, workspace: dict[str, object]
) -> tuple[str, ...]:
    """Return an inherited or explicit string-list package field."""
    value = _inherit(table, key, workspace)
    if isinstance(value, list) and all(isinstance(item, str) for item in value):
        return tuple(value)
    return ()


def _manifest_bin_names(
    manifest_dir: Path, manifest: dict[str, object], name: str
) -> tuple[str, ...]:
    """Return explicit bin names, or the default bin when ``src/main.rs`` exists."""
    bins = manifest.get("bin")
    if isinstance(bins, list):
        names = tuple(
            entry["name"]
            for entry in bins
            if isinstance(entry, dict) and isinstance(entry.get("name"), str)
        )
        if names:
            return names
    return (name,) if (manifest_dir / "src" / "main.rs").is_file() else ()


def find_workspace_root(start: Path) -> Path:
    """Walk from *start* to the nearest manifest declaring a workspace.

    Parameters
    ----------
    start : Path
        A directory inside the workspace.

    Returns
    -------
    Path
        The directory holding the workspace ``Cargo.toml``.

    """
    for directory in (start, *start.parents):
        manifest = directory / "Cargo.toml"
        if not manifest.is_file():
            continue
        with manifest.open("rb") as handle:
            parsed = tomllib.load(handle)
        if "workspace" in parsed:
            return directory
    fail(f"no workspace manifest found above {start}")
    return start  # pragma: no cover - fail always raises.


def load_package_facts(manifest_path: Path, workspace_manifest: Path) -> PackageFacts:
    """Load the values Cargo would export for the package at *manifest_path*.

    Parameters
    ----------
    manifest_path : Path
        Path to the package's ``Cargo.toml``.
    workspace_manifest : Path
        Path to the workspace root ``Cargo.toml``.

    Returns
    -------
    PackageFacts
        The package metadata needed for environment synthesis.

    """
    try:
        with manifest_path.open("rb") as handle:
            manifest = tomllib.load(handle)
        with workspace_manifest.open("rb") as handle:
            workspace_manifest_data = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError) as error:
        fail(f"cannot read package manifest {manifest_path}: {error}")
    package = manifest.get("package")
    if not isinstance(package, dict) or not isinstance(package.get("name"), str):
        fail(f"manifest {manifest_path} has no [package] name")
    workspace = workspace_manifest_data.get("workspace", {}).get("package", {})
    if not isinstance(workspace, dict):
        workspace = {}
    name = package["name"]
    manifest_dir = manifest_path.parent
    return PackageFacts(
        name=name,
        manifest_dir=manifest_dir,
        manifest_path=manifest_path,
        version=_string_field(package, "version", workspace),
        authors=_list_field(package, "authors", workspace),
        description=_string_field(package, "description", workspace),
        homepage=_string_field(package, "homepage", workspace),
        license=_string_field(package, "license", workspace),
        license_file=_string_field(package, "license-file", workspace),
        readme=_string_field(package, "readme", workspace),
        repository=_string_field(package, "repository", workspace),
        rust_version=_string_field(package, "rust-version", workspace),
        bin_names=_manifest_bin_names(manifest_dir, manifest, name),
    )
