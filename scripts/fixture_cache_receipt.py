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
import json
import os
import tempfile
import typing as typ
from pathlib import Path

from fixture_lockfile_discovery import discover_prefetched_manifests

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: The environment variable the Makefile exports to its Nextest children.
#: ``--setup-command`` treats its absence as "no hand-off" and validates.
RECEIPT_ENV_VAR = "RSTEST_BDD_FIXTURE_CACHE_RECEIPT"

#: Schema version of the receipt; bump it when a field's meaning changes.
RECEIPT_SCHEMA_VERSION = 1


class ReceiptError(RuntimeError):
    """A receipt is missing, unreadable, or not in the expected shape.

    The messages live with the error, rather than at each raise site, so the
    one wording a failure report carries has a single definition.
    """

    @staticmethod
    def missing_message(path: Path) -> str:
        """Return the message for an absent receipt."""
        return f"fixture cache receipt does not exist: {path}"

    @staticmethod
    def unreadable_message(path: Path, error: OSError) -> str:
        """Return the message for a receipt that could not be read."""
        return f"fixture cache receipt could not be read: {path}: {error}"

    @staticmethod
    def invalid_json_message(path: Path, error: json.JSONDecodeError) -> str:
        """Return the message for a receipt that is not valid JSON."""
        return f"fixture cache receipt is not valid JSON: {path}: {error}"

    @staticmethod
    def not_object_message(path: Path) -> str:
        """Return the message for a document that is not a JSON object."""
        return f"fixture cache receipt {path} is not a JSON object"

    @staticmethod
    def schema_version_message(path: Path, found: object, expected: int) -> str:
        """Return the message for an incompatible schema version."""
        return (
            f"fixture cache receipt {path} has schema version {found!r}, "
            f"expected {expected}"
        )

    @staticmethod
    def missing_string_message(path: Path, name: str) -> str:
        """Return the message for a missing or non-string field."""
        return f"fixture cache receipt {path} has no string {name!r} field"

    @staticmethod
    def manifest_entry_message(path: Path) -> str:
        """Return the message for a manifest entry that is not a table."""
        return f"fixture cache receipt {path} has a manifest entry that is not a table"

    @staticmethod
    def manifest_list_message(path: Path) -> str:
        """Return the message for a document with no manifest list."""
        return f"fixture cache receipt {path} has no manifest list"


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
    cargo_home: str
    manifests: tuple[ManifestDigest, ...]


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


def receipt_for_manifests(
    root: Path, env: cabc.Mapping[str, str], manifests: cabc.Sequence[Path]
) -> CacheReceipt:
    """Return the evidence for *manifests* under *env*'s Cargo home."""
    return CacheReceipt(
        schema_version=RECEIPT_SCHEMA_VERSION,
        cargo_home=str(resolve_cargo_home(env)),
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


def _schema_and_home_mismatch(recorded: CacheReceipt, cargo_home: str) -> str | None:
    """Return why the receipt's global fields differ, or None."""
    if recorded.schema_version != RECEIPT_SCHEMA_VERSION:
        return (
            f"receipt schema version {recorded.schema_version} is not "
            f"{RECEIPT_SCHEMA_VERSION}"
        )
    if recorded.cargo_home != cargo_home:
        return f"Cargo home changed from {recorded.cargo_home} to {cargo_home}"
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
    reason = _schema_and_home_mismatch(recorded, expected.cargo_home)
    if reason is not None:
        return reason
    return _manifest_set_mismatch(recorded, expected) or _content_mismatch(
        recorded, expected
    )


def manifest_receipt_mismatch(
    recorded: CacheReceipt, cargo_home: Path, wanted: ManifestDigest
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
    reason = _schema_and_home_mismatch(recorded, str(cargo_home))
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
        found = recorded_by_path.get(wanted.manifest)
        if found is None:
            return f"manifest set changed; missing [{wanted.manifest!r}]"
        if found.manifest_sha256 != wanted.manifest_sha256:
            return f"manifest {wanted.manifest} changed"
        if found.lockfile_sha256 != wanted.lockfile_sha256:
            return f"lockfile {wanted.lockfile} changed"
    return None


def _string_field(document: cabc.Mapping[str, object], name: str, path: Path) -> str:
    """Return *document*'s *name* field as a string, or raise ReceiptError."""
    value = document.get(name)
    if not isinstance(value, str):
        raise ReceiptError(ReceiptError.missing_string_message(path, name))
    return value


def _manifest_digest_from_document(value: object, path: Path) -> ManifestDigest:
    """Return one manifest entry from a parsed receipt document."""
    if not isinstance(value, dict):
        raise ReceiptError(ReceiptError.manifest_entry_message(path))
    return ManifestDigest(
        manifest=_string_field(value, "manifest", path),
        manifest_sha256=_string_field(value, "manifest_sha256", path),
        lockfile=_string_field(value, "lockfile", path),
        lockfile_sha256=_string_field(value, "lockfile_sha256", path),
    )


def _receipt_from_document(document: object, path: Path) -> CacheReceipt:
    """Return the receipt *document* describes, or raise ReceiptError."""
    if not isinstance(document, dict):
        raise ReceiptError(ReceiptError.not_object_message(path))
    schema_version = document.get("schema_version")
    if schema_version != RECEIPT_SCHEMA_VERSION:
        raise ReceiptError(
            ReceiptError.schema_version_message(
                path, schema_version, RECEIPT_SCHEMA_VERSION
            )
        )
    cargo_home = _string_field(document, "cargo_home", path)
    manifests = document.get("manifests")
    if not isinstance(manifests, list):
        raise ReceiptError(ReceiptError.manifest_list_message(path))
    return CacheReceipt(
        schema_version=RECEIPT_SCHEMA_VERSION,
        cargo_home=cargo_home,
        manifests=tuple(
            _manifest_digest_from_document(entry, path) for entry in manifests
        ),
    )


def load_receipt(path: Path) -> CacheReceipt:
    """Read the receipt at *path*, or raise :class:`ReceiptError`.

    Returns
    -------
    CacheReceipt
        The evidence the document records.

    Raises
    ------
    ReceiptError
        The file is missing, unreadable, not valid JSON, or not the expected
        shape.
    """
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError as error:
        raise ReceiptError(ReceiptError.missing_message(path)) from error
    except OSError as error:
        raise ReceiptError(ReceiptError.unreadable_message(path, error)) from error
    try:
        document = json.loads(text)
    except json.JSONDecodeError as error:
        raise ReceiptError(ReceiptError.invalid_json_message(path, error)) from error
    return _receipt_from_document(document, path)


def write_receipt(receipt: CacheReceipt, path: Path) -> None:
    """Write *receipt* to *path* atomically.

    The temporary file lives beside the destination and is replaced into
    place, so a child that reads concurrently sees either the previous
    complete document or the new one, never a partial write.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(dataclasses.asdict(receipt), indent=2, sort_keys=True)
    descriptor, temporary_name = tempfile.mkstemp(
        prefix=f".{path.name}.", suffix=".tmp", dir=path.parent
    )
    temporary = Path(temporary_name)
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
            handle.write(payload + "\n")
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)


__all__ = [
    "RECEIPT_ENV_VAR",
    "RECEIPT_SCHEMA_VERSION",
    "CacheReceipt",
    "ManifestDigest",
    "ReceiptError",
    "expected_receipt",
    "load_receipt",
    "manifest_digest",
    "manifest_receipt_mismatch",
    "receipt_for_manifests",
    "receipt_mismatch",
    "resolve_cargo_home",
    "write_receipt",
]
