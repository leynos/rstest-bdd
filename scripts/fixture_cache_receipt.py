#!/usr/bin/env python3
"""Record and compare the evidence one fixture-cache validation produces.

A ``make test`` invocation validates the workspace root and every fixture its
Nextest setup scripts cover, once, and hands its children a receipt. The
receipt is only reusable while the inputs that decide whether the warmed
package cache still answers the same locked resolution are unchanged: the
resolved Cargo home, the covered manifest set, and each manifest's and
lockfile's SHA-256 digest. This module owns that evidence, its JSON shape, and
the comparison; the command orchestration lives in
``validate_fixture_cache.py``.

Keeping the evidence here lets the receipt be tested without a subprocess or a
Cargo run, and keeps each module inside the repository's 400-line budget.
"""

import dataclasses
import hashlib
import typing as typ
from pathlib import Path

from fixture_lockfile_discovery import (
    discover_fixture_manifests,
    discover_prefetched_manifests,
    iter_cargo_manifests,
)

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    import collections.abc as cabc

#: The environment variable the Makefile exports to its Nextest children.
#: ``--setup-command`` treats its absence as "no hand-off" and validates.
RECEIPT_ENV_VAR = "RSTEST_BDD_FIXTURE_CACHE_RECEIPT"

#: The random token the Makefile generates for one invocation. The receipt
#: records it, and a setup command requires the same token, so a receipt
#: left behind by a failed run cannot be reused without this invocation's
#: environment.
INVOCATION_TAG_ENV_VAR = "RSTEST_BDD_FIXTURE_CACHE_TOKEN"

#: Schema version of the receipt; bump it when a field's meaning changes.
RECEIPT_SCHEMA_VERSION = 2


@dataclasses.dataclass(frozen=True, slots=True)
class ManifestDigest:
    """The digest of one manifest and its sibling lockfile.

    Paths are repository-relative POSIX strings so the receipt reads the same
    way on every platform and contains no machine-specific absolute path.
    """

    manifest: str
    manifest_sha256: str
    lockfile: str
    lockfile_sha256: str


@dataclasses.dataclass(frozen=True, slots=True)
class CacheReceipt:
    """The evidence one validation run records for its Nextest children."""

    schema_version: int
    invocation_token: str
    cargo_home: str
    workspace_sha256: str
    manifests: tuple[ManifestDigest, ...]


@dataclasses.dataclass(frozen=True, slots=True)
class CacheEnvironment:
    """The current invocation's evidence, outside the per-manifest entries.

    Grouping these keeps the per-command comparison inside the argument budget
    and makes the three global inputs explicit.
    """

    cargo_home: Path
    invocation_token: str
    workspace_sha256: str


def resolve_cargo_home(env: cabc.Mapping[str, str]) -> Path:
    """Return the package-cache home Cargo resolves from *env*.

    Cargo reads ``CARGO_HOME`` when it is set (relative values resolve against
    the working directory) and otherwise ``$HOME/.cargo`` (``%USERPROFILE%``
    on Windows). The receipt records this resolved path, because a different
    cache cannot answer the resolution that was validated.

    Returns
    -------
    Path
        The resolved Cargo home.
    """
    configured = env.get("CARGO_HOME", "")
    if configured:
        return Path(configured).expanduser().resolve()
    home = env.get("HOME") or env.get("USERPROFILE")
    base = Path(home).expanduser() if home else Path.home()
    return (base / ".cargo").resolve()


def _digest(path: Path) -> str:
    """Return the SHA-256 hex digest of *path*'s bytes."""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def manifest_digest(root: Path, manifest: Path) -> ManifestDigest:
    """Return the digest of *manifest* and its sibling ``Cargo.lock``.

    Parameters
    ----------
    root : Path
        The repository root the recorded paths are relative to.
    manifest : Path
        The manifest to digest. Its lockfile is ``Cargo.lock`` in the same
        directory.

    Returns
    -------
    ManifestDigest
        The repository-relative paths and their SHA-256 digests.
    """
    lockfile = manifest.parent / "Cargo.lock"
    return ManifestDigest(
        manifest=manifest.relative_to(root).as_posix(),
        manifest_sha256=_digest(manifest),
        lockfile=lockfile.relative_to(root).as_posix(),
        lockfile_sha256=_digest(lockfile),
    )


def workspace_manifest_paths(root: Path) -> list[Path]:
    """Return the local manifests that feed the validated resolutions.

    The root workspace resolution reads its own manifest, its members, and the
    manifests of its path overrides. A fixture's locked resolution reads its
    own manifest and the manifests of its local path dependencies. Hashing
    every discovered manifest that is not a standalone fixture covers both
    graphs; a change to an unrelated manifest only causes revalidation.

    Returns
    -------
    list[Path]
        The workspace and path-dependency manifests, sorted.
    """
    fixtures = set(discover_fixture_manifests(root))
    return sorted(path for path in iter_cargo_manifests(root) if path not in fixtures)


def workspace_digest(root: Path) -> str:
    """Return the digest of every workspace and path-dependency manifest.

    Returns
    -------
    str
        The SHA-256 hex digest of the sorted path/digest pairs.
    """
    digest = hashlib.sha256()
    for path in workspace_manifest_paths(root):
        digest.update(path.relative_to(root).as_posix().encode("utf-8"))
        digest.update(b"\0")
        digest.update(_digest(path).encode("ascii"))
        digest.update(b"\0")
    return digest.hexdigest()


#: The relative path, size, modification time, and change time of one input.
type InputFingerprint = tuple[tuple[str, int, int, int], ...]


def input_fingerprint(root: Path) -> InputFingerprint:
    """Return the write metadata of every manifest and lockfile Cargo may read.

    Content digests cannot see an edit that starts and ends between two reads.
    Size and the nanosecond modification and change times move on any write, so
    comparing this fingerprint around a fetch detects an edit that reverts to
    its earlier content before the next digest is taken.

    Returns
    -------
    InputFingerprint
        Sorted ``(relative path, size, mtime_ns, ctime_ns)`` entries.
    """
    recorded: dict[str, tuple[int, int, int]] = {}
    for manifest in iter_cargo_manifests(root):
        for path in (manifest, manifest.parent / "Cargo.lock"):
            if not path.is_file():
                continue
            metadata = path.stat()
            recorded[path.relative_to(root).as_posix()] = (
                metadata.st_size,
                metadata.st_mtime_ns,
                metadata.st_ctime_ns,
            )
    return tuple(
        (name, size, modified, changed)
        for name, (size, modified, changed) in sorted(recorded.items())
    )


def manifest_entry(receipt: CacheReceipt, relative: str) -> ManifestDigest | None:
    """Return the entry *receipt* records for *relative*, or None."""
    return next(
        (entry for entry in receipt.manifests if entry.manifest == relative),
        None,
    )


def cache_environment(root: Path, env: cabc.Mapping[str, str]) -> CacheEnvironment:
    """Return the current invocation's global evidence.

    Returns
    -------
    CacheEnvironment
        The resolved Cargo home, invocation token, and workspace digest.
    """
    return CacheEnvironment(
        cargo_home=resolve_cargo_home(env),
        invocation_token=env.get(INVOCATION_TAG_ENV_VAR, ""),
        workspace_sha256=workspace_digest(root),
    )


def receipt_for_manifests(
    root: Path, env: cabc.Mapping[str, str], manifests: cabc.Sequence[Path]
) -> CacheReceipt:
    """Return the evidence for *manifests* under *env*'s Cargo home."""
    environment = cache_environment(root, env)
    return CacheReceipt(
        schema_version=RECEIPT_SCHEMA_VERSION,
        invocation_token=environment.invocation_token,
        cargo_home=str(environment.cargo_home),
        workspace_sha256=environment.workspace_sha256,
        manifests=tuple(manifest_digest(root, manifest) for manifest in manifests),
    )


def expected_receipt(root: Path, env: cabc.Mapping[str, str]) -> CacheReceipt:
    """Return the evidence a clean validation would record for *root*.

    The manifest set is the workspace root plus every fixture a test route
    spawns, which is exactly the set the Nextest setup commands cover.

    Returns
    -------
    CacheReceipt
        The current evidence, including the resolved Cargo home.
    """
    return receipt_for_manifests(root, env, discover_prefetched_manifests(root))


def _global_mismatch(
    recorded: CacheReceipt, environment: CacheEnvironment
) -> str | None:
    """Return why the receipt's global fields differ, or None."""
    if recorded.schema_version != RECEIPT_SCHEMA_VERSION:
        return (
            f"receipt schema version {recorded.schema_version} is not "
            f"{RECEIPT_SCHEMA_VERSION}"
        )
    if recorded.invocation_token != environment.invocation_token:
        return "invocation token changed"
    if recorded.cargo_home != str(environment.cargo_home):
        return (
            f"Cargo home changed from {recorded.cargo_home} to {environment.cargo_home}"
        )
    if recorded.workspace_sha256 != environment.workspace_sha256:
        return "workspace or path-dependency manifests changed"
    return None


def receipt_mismatch(recorded: CacheReceipt, expected: CacheReceipt) -> str | None:
    """Return why *recorded* cannot vouch for *expected*, or None.

    Every input that decides whether the warmed cache still answers the same
    locked resolution is compared: the Cargo home, the covered manifest set,
    and each manifest and lockfile digest. A reason is always a bounded,
    human-readable phrase naming the input that changed.

    Returns
    -------
    str | None
        None when the receipt is reusable, otherwise the mismatch reason.
    """
    environment = CacheEnvironment(
        cargo_home=Path(expected.cargo_home),
        invocation_token=expected.invocation_token,
        workspace_sha256=expected.workspace_sha256,
    )
    reason = _global_mismatch(recorded, environment)
    if reason is not None:
        return reason
    return _manifest_set_mismatch(recorded, expected) or _content_mismatch(
        recorded, expected
    )


def manifest_receipt_mismatch(
    recorded: CacheReceipt, environment: CacheEnvironment, wanted: ManifestDigest
) -> str | None:
    """Return why *recorded* cannot vouch for *wanted*, or None.

    This is the per-command check. A Nextest setup command is responsible for
    one manifest, so it compares the receipt's entry for exactly that manifest,
    its sibling lockfile, and the resolved Cargo home. A changed entry for
    another manifest is that manifest's own command's concern, and does not
    make this command's evidence insufficient.

    Returns
    -------
    str | None
        None when the receipt covers *wanted*, otherwise the reason.
    """
    reason = _global_mismatch(recorded, environment)
    if reason is not None:
        return reason
    found = next(
        (entry for entry in recorded.manifests if entry.manifest == wanted.manifest),
        None,
    )
    if found is None:
        return f"manifest {wanted.manifest} is not covered by the receipt"
    if found.manifest_sha256 != wanted.manifest_sha256:
        return f"manifest {wanted.manifest} changed"
    if found.lockfile != wanted.lockfile:
        return f"lockfile path for {wanted.manifest} changed"
    if found.lockfile_sha256 != wanted.lockfile_sha256:
        return f"lockfile {wanted.lockfile} changed"
    return None


def _manifest_set_mismatch(
    recorded: CacheReceipt, expected: CacheReceipt
) -> str | None:
    """Return why the recorded and expected manifest sets differ, or None."""
    recorded_paths = {entry.manifest for entry in recorded.manifests}
    expected_paths = {entry.manifest for entry in expected.manifests}
    if recorded_paths == expected_paths:
        return None
    missing = sorted(expected_paths - recorded_paths)
    unexpected = sorted(recorded_paths - expected_paths)
    return f"manifest set changed; missing {missing}, unexpected {unexpected}"


def _content_mismatch(recorded: CacheReceipt, expected: CacheReceipt) -> str | None:
    """Return the first manifest or lockfile digest that differs, or None."""
    recorded_by_path = {entry.manifest: entry for entry in recorded.manifests}
    for wanted in expected.manifests:
        found = recorded_by_path[wanted.manifest]
        if found.manifest_sha256 != wanted.manifest_sha256:
            return f"manifest {wanted.manifest} changed"
        if found.lockfile_sha256 != wanted.lockfile_sha256:
            return f"lockfile {wanted.lockfile} changed"
    return None


__all__ = [
    "INVOCATION_TAG_ENV_VAR",
    "RECEIPT_ENV_VAR",
    "RECEIPT_SCHEMA_VERSION",
    "CacheEnvironment",
    "CacheReceipt",
    "InputFingerprint",
    "ManifestDigest",
    "cache_environment",
    "expected_receipt",
    "input_fingerprint",
    "manifest_digest",
    "manifest_entry",
    "manifest_receipt_mismatch",
    "receipt_for_manifests",
    "receipt_mismatch",
    "resolve_cargo_home",
    "workspace_digest",
    "workspace_manifest_paths",
]
