#!/usr/bin/env python3
"""Record the non-manifest inputs that decide a fixture-cache resolution.

A fixture's locked resolution reads more than its manifest and lockfile: Cargo
merges configuration from the repository's `.cargo` directory and the Cargo
home, where source replacement, registries, and environment defaults can change
how a fetch behaves. A receipt that ignored that configuration could be reused
after a change that invalidates the warmed cache. This module owns the Cargo
configuration digest, the file digest both evidence modules share, and the
write-metadata fingerprint the validator compares around each fetch.
"""

import hashlib
import typing as typ

from fixture_lockfile_discovery import (
    discover_prefetched_manifests,
    iter_cargo_manifests,
)

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    import collections.abc as cabc
    from pathlib import Path

#: The label, size, modification time, and change time of one input.
type InputFingerprint = tuple[tuple[str, int, int, int], ...]


def covered_manifests(root: Path, manifests: cabc.Sequence[Path] | None) -> list[Path]:
    """Return the manifests this run validates, in discovery order.

    Returns
    -------
    list[Path]
        The covered manifests.
    """
    if manifests is not None:
        return list(manifests)
    return discover_prefetched_manifests(root)


def file_sha256(path: Path) -> str:
    """Return the SHA-256 hex digest of *path*'s bytes."""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def cargo_config_paths(root: Path, cargo_home: Path) -> tuple[tuple[str, Path], ...]:
    """Return the labels and paths of the Cargo configuration files.

    Cargo merges `.cargo` configuration from the working directory and every
    ancestor, then the Cargo home's. The repository root is the validator's
    working directory, so its ancestors are part of the resolution too.

    Returns
    -------
    tuple[tuple[str, Path], ...]
        The repository's and ancestors' `.cargo` files followed by the Cargo
        home's, with duplicates removed by path.
    """
    labelled: dict[Path, str] = {}
    for directory in (root, *root.parents):
        for name in ("config.toml", "config"):
            path = directory / ".cargo" / name
            label = (
                path.relative_to(root).as_posix()
                if path.is_relative_to(root)
                else str(path)
            )
            labelled.setdefault(path, label)
    for name in ("config.toml", "config"):
        path = cargo_home / name
        labelled.setdefault(path, f"cargo-home/{name}")
    return tuple((label, path) for path, label in labelled.items())


def cargo_config_digest(root: Path, cargo_home: Path) -> str:
    """Return the digest of every present Cargo configuration file.

    Returns
    -------
    str
        The SHA-256 hex digest of the labelled configuration contents.
    """
    digest = hashlib.sha256()
    for label, path in cargo_config_paths(root, cargo_home):
        if not path.is_file():
            continue
        digest.update(label.encode("utf-8"))
        digest.update(b"\0")
        digest.update(file_sha256(path).encode("ascii"))
        digest.update(b"\0")
    return digest.hexdigest()


def input_fingerprint(root: Path, cargo_home: Path) -> InputFingerprint:
    """Return write metadata for every manifest, lockfile, and config file.

    The validator compares this fingerprint around each fetch as a best-effort
    detector of a reverted edit; coarse filesystem timestamps or a writer that
    restores the timestamps can hide one.

    Returns
    -------
    InputFingerprint
        Sorted ``(label, size, mtime_ns, ctime_ns)`` entries.
    """
    recorded: dict[str, tuple[int, int, int]] = {}
    for label, path in cargo_config_paths(root, cargo_home):
        _record(recorded, label, path)
    for manifest in iter_cargo_manifests(root):
        relative = manifest.relative_to(root)
        _record(recorded, relative.as_posix(), manifest)
        lockfile = manifest.parent / "Cargo.lock"
        _record(recorded, (relative.parent / "Cargo.lock").as_posix(), lockfile)
    return tuple(
        (name, size, modified, changed)
        for name, (size, modified, changed) in sorted(recorded.items())
    )


def _record(recorded: dict[str, tuple[int, int, int]], label: str, path: Path) -> None:
    """Record *path*'s write metadata under *label* when the file exists."""
    if path.is_file():
        recorded[label] = _write_metadata(path)


def _write_metadata(path: Path) -> tuple[int, int, int]:
    """Return *path*'s size, modification time, and change time."""
    metadata = path.stat()
    return metadata.st_size, metadata.st_mtime_ns, metadata.st_ctime_ns
