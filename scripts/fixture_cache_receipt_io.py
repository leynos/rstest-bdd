#!/usr/bin/env python3
"""Read and write the fixture-cache receipt document.

The receipt's evidence and comparison live in ``fixture_cache_receipt.py``;
this module owns its JSON shape, the strict parser, the named errors, and the
atomic write. Keeping the I/O boundary here leaves the evidence module inside
the repository's 400-line budget and lets the document be tested without a
validation run.
"""

import dataclasses
import json
import os
import tempfile
import typing as typ
from pathlib import Path

from fixture_cache_receipt import (
    RECEIPT_SCHEMA_VERSION,
    CacheReceipt,
    ManifestDigest,
)

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    import collections.abc as cabc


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
    def unreadable_message(path: Path, error: OSError | UnicodeDecodeError) -> str:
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
    manifests = document.get("manifests")
    if not isinstance(manifests, list):
        raise ReceiptError(ReceiptError.manifest_list_message(path))
    return CacheReceipt(
        schema_version=RECEIPT_SCHEMA_VERSION,
        invocation_token=_string_field(document, "invocation_token", path),
        cargo_home=_string_field(document, "cargo_home", path),
        workspace_sha256=_string_field(document, "workspace_sha256", path),
        config_sha256=_string_field(document, "config_sha256", path),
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
    text = _read_receipt_text(path)
    try:
        document = json.loads(text)
    except json.JSONDecodeError as error:
        raise ReceiptError(ReceiptError.invalid_json_message(path, error)) from error
    return _receipt_from_document(document, path)


def _read_receipt_text(path: Path) -> str:
    """Return *path*'s UTF-8 text, or raise :class:`ReceiptError`."""
    try:
        return path.read_text(encoding="utf-8")
    except FileNotFoundError as error:
        raise ReceiptError(ReceiptError.missing_message(path)) from error
    except UnicodeDecodeError as error:
        raise ReceiptError(ReceiptError.unreadable_message(path, error)) from error
    except OSError as error:
        raise ReceiptError(ReceiptError.unreadable_message(path, error)) from error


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
    "ReceiptError",
    "load_receipt",
    "write_receipt",
]
