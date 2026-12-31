"""Upload admitted candidate archives to crates.io, resumable and guarded.

This is the only code path allowed to send candidate bytes to a registry. It
admits the retained candidate before it touches credentials, then, in
``lading.toml`` order, skips a version only when the index already records a
checksum-identical entry, and otherwise sends the exact admitted archive in
the Cargo registry publish envelope to ``/api/v1/crates/new``. After each
upload it polls the sparse index until the version is visible with the
expected checksum before moving to the next crate. A checksum mismatch or an
ambiguous upload outcome stops the run instead of continuing.
"""

import dataclasses as dc
import json
import time
import typing as typ

from release_admit import Admission, AdmissionExpectations, admit_report_file
from release_command import ReleaseGateError
from release_registry import (
    DEFAULT_INDEX_BASE,
    Transport,
    http_transport,
    index_entry,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_archives import ArchiveRecord
    from release_inventory import CandidateSet

DEFAULT_API_BASE = "https://crates.io"
_HTTP_OK = 200
_HTTP_MULTIPLE_CHOICES = 300
_U32 = 4


def metadata_for(archive: ArchiveRecord) -> dict[str, object]:
    """Derive Cargo publish metadata from the normalized manifest record.

    Parameters
    ----------
    archive:
        The inspected archive.

    Returns
    -------
    dict[str, object]
        The ``metadata`` object of the publish envelope: name, version,
        dependencies, Rust floor and the remaining manifest fields Cargo
        forwards.
    """
    deps: list[dict[str, object]] = []
    for spec in archive.dependencies.values():
        key = str(spec["key"])
        name = str(spec["name"])
        deps.append({
            "name": name,
            "version_req": spec.get("version", "*"),
            "features": list(typ.cast("list[str]", spec.get("features", []))),
            "optional": bool(spec.get("optional", False)),
            "default_features": bool(spec.get("default-features", True)),
            "target": spec.get("target"),
            "kind": spec.get("kind", "normal"),
            "registry": spec.get("registry"),
            "explicit_name_in_toml": key if key != name else None,
        })
    return {
        "name": archive.name,
        "vers": archive.version,
        "deps": deps,
        "features": {},
        "authors": [],
        "description": None,
        "documentation": None,
        "homepage": None,
        "readme": None,
        "readme_file": None,
        "keywords": [],
        "categories": [],
        "license": None,
        "license_file": None,
        "repository": None,
        "badges": {},
        "links": None,
        "rust_version": archive.rust_version,
    }


def encode_envelope(metadata: dict[str, object], archive: bytes) -> bytes:
    """Return the ``PUT /api/v1/crates/new`` body for one archive.

    Parameters
    ----------
    metadata:
        The JSON metadata object.
    archive:
        The exact ``.crate`` bytes.

    Returns
    -------
    bytes
        ``u32 le len(json) || json || u32 le len(crate) || crate``.
    """
    payload = json.dumps(metadata, separators=(",", ":")).encode("utf-8")
    return (
        len(payload).to_bytes(4, "little")
        + payload
        + len(archive).to_bytes(4, "little")
        + archive
    )


def decode_envelope(body: bytes) -> tuple[dict[str, object], bytes]:
    """Parse a publish envelope; inverse of :func:`encode_envelope`."""
    if len(body) < 2 * _U32:
        message = "publish envelope is too short"
        raise ReleaseGateError(message)
    json_len = int.from_bytes(body[:4], "little")
    meta_end = _U32 + json_len
    if meta_end + _U32 > len(body):
        message = "publish envelope metadata length exceeds body"
        raise ReleaseGateError(message)
    metadata = json.loads(body[4:meta_end].decode("utf-8"))
    crate_len = int.from_bytes(body[meta_end : meta_end + _U32], "little")
    crate = body[meta_end + _U32 : meta_end + _U32 + crate_len]
    if len(crate) != crate_len:
        message = "publish envelope crate length does not match body"
        raise ReleaseGateError(message)
    return metadata, crate


@dc.dataclass(frozen=True, slots=True)
class Publisher:
    """Configuration for uploading admitted archives.

    Attributes
    ----------
    api_base:
        Registry API base URL.
    index_base:
        Sparse index base URL.
    token:
        crates.io API token, read only after admission.
    transport:
        Upload transport; defaults to HTTPS.
    timeout:
        Index poll timeout in seconds.
    lookup:
        Index lookup ``(name, version, base)``; defaults to the sparse index.
    sleep:
        Delay function used between index polls; defaults to ``time.sleep``.
    clock:
        Monotonic clock used for the poll deadline; defaults to
        ``time.monotonic``.
    """

    api_base: str = DEFAULT_API_BASE
    index_base: str = DEFAULT_INDEX_BASE
    token: str = ""
    transport: Transport = http_transport
    timeout: float = 600.0
    lookup: cabc.Callable[[str, str, str], dict[str, object] | None] = index_entry
    sleep: cabc.Callable[[float], None] | None = None
    clock: cabc.Callable[[], float] | None = None


def _publish_one(
    archive: ArchiveRecord,
    publisher: Publisher,
) -> str:
    """Publish one archive unless already present with the same checksum."""
    expected_cksum = archive.sha256
    existing = publisher.lookup(archive.name, archive.version, publisher.index_base)
    if existing is not None:
        if existing.get("cksum") == expected_cksum:
            return "skipped"
        message = (
            f"{archive.name} {archive.version} is already published with checksum "
            f"{existing.get('cksum')!r}, not the admitted {expected_cksum!r}"
        )
        raise ReleaseGateError(message)
    crate = archive.path.read_bytes()
    body = encode_envelope(metadata_for(archive), crate)
    headers = {
        "Authorization": publisher.token,
        "Content-Type": "application/octet-stream",
        "Accept": "application/json",
    }
    status, response = publisher.transport(
        f"{publisher.api_base.rstrip('/')}/api/v1/crates/new", body, headers
    )
    if status < _HTTP_OK or status >= _HTTP_MULTIPLE_CHOICES:
        message = (
            f"upload of {archive.name} {archive.version} returned HTTP {status}: "
            f"{response.decode('utf-8', 'replace')[:500]}"
        )
        raise ReleaseGateError(message)
    if not _wait_indexed(archive, publisher):
        message = (
            f"{archive.name} {archive.version} was not indexed with checksum "
            f"{expected_cksum} within {publisher.timeout}s"
        )
        raise ReleaseGateError(message)
    return "published"


def _wait_indexed(archive: ArchiveRecord, publisher: Publisher) -> bool:
    """Poll the index until *archive* appears with the expected checksum."""
    clock = publisher.clock or time.monotonic
    sleep = publisher.sleep or time.sleep
    deadline = clock() + publisher.timeout
    delay = 1.0
    while clock() < deadline:
        entry = publisher.lookup(archive.name, archive.version, publisher.index_base)
        if entry is not None:
            return entry.get("cksum") == archive.sha256
        sleep(delay)
        delay = min(delay * 2, 30.0)
    return False


def publish_archives(
    candidate: CandidateSet, publisher: Publisher
) -> list[tuple[str, str]]:
    """Publish every archive in *candidate* in release order.

    Parameters
    ----------
    candidate:
        Admitted candidate archives in ``lading.toml`` order.
    publisher:
        Upload configuration.

    Returns
    -------
    list[tuple[str, str]]
        One ``(name, action)`` pair per archive, where action is
        ``"published"`` or ``"skipped"``.
    """
    return [
        (archive.name, _publish_one(archive, publisher))
        for archive in candidate.archives
    ]


@dc.dataclass(frozen=True, slots=True)
class AdmissionContext:
    """The publication authority a candidate is admitted against.

    Attributes
    ----------
    report_path:
        Qualification report to admit.
    revision:
        Source revision the release must come from.
    target:
        Target triple the qualification ran on.
    toolchains:
        ``rustc --version`` text keyed by floor.
    """

    report_path: Path
    revision: str
    target: str | None = None
    toolchains: cabc.Mapping[str, str] | None = None


def admit_candidate(candidate: CandidateSet, context: AdmissionContext) -> Admission:
    """Return the admission decision for *candidate* from *context*'s report.

    Returns
    -------
    Admission
        The admission decision; call :meth:`Admission.require` to raise.
    """
    return admit_report_file(
        context.report_path,
        candidate,
        AdmissionExpectations(
            expected_revision=context.revision,
            expected_target=context.target,
            toolchains=context.toolchains,
        ),
    )


def publish_candidate(
    candidate: CandidateSet,
    publisher: Publisher,
    context: AdmissionContext,
) -> list[tuple[str, str]]:
    """Admit *candidate* from *context*'s report, then publish its archives.

    Returns
    -------
    list[tuple[str, str]]
        One ``(name, action)`` pair per archive in release order.
    """
    admit_candidate(candidate, context).require()
    return publish_archives(candidate, publisher)
